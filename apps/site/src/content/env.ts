export type EnvGroup =
	| 'reseau'
	| 'donnees'
	| 'sessions'
	| 'secrets'
	| 'vocal'
	| 'turn'
	| 'oauth'
	| 'smtp'
	| 'gif'
	| 'messages'
	| 'nex'
	| 'jeux'
	| 'mods'
	| 'scripts'
	| 'journal';

export type EnvVar = {
	name: string;
	service: 'rcord-server' | 'rcord-voice' | 'rcord-cli' | 'scripts' | 'nex';
	group: EnvGroup;
	fallback: string;
	rule: string;
	secret?: boolean;
	guide?: string;
};

export const ENV_GROUPS: Record<EnvGroup, string> = {
	reseau: 'Réseau, proxy et origines',
	donnees: 'Données et base SQLite',
	sessions: 'Sessions, inscriptions et gateway',
	secrets: 'Secrets de l’instance',
	vocal: 'Vocal et SFU',
	turn: 'STUN et TURN',
	oauth: 'Connexions vérifiées',
	smtp: 'E-mail et compte',
	gif: 'GIF',
	messages: 'Messages et réactions',
	nex: 'Bot officiel Nex',
	jeux: 'Mini-jeux',
	mods: 'Modding et Marketplace',
	scripts: 'Scripts d’installation',
	journal: 'Journal'
};

export const ENV_VARS: EnvVar[] = [
	{
		name: 'RCORD_HTTP_BIND',
		service: 'rcord-server',
		group: 'reseau',
		fallback: '127.0.0.1:8080',
		rule: 'Adresse `ip:port` d’écoute de l’API et du gateway. Quelle qu’elle soit, le serveur ne répond en HTTP clair qu’aux clients de sa propre machine : une requête distante qui ne passe pas par un proxy de confiance transmettant `X-Forwarded-Proto: https` reçoit 403 (code `40030`).',
		guide: '/guides/caddy-https'
	},
	{
		name: 'RCORD_PUBLIC_HOST',
		service: 'rcord-server',
		group: 'reseau',
		fallback: '127.0.0.1',
		rule: 'Nom public de l’instance. `install-pi.sh` exige un nom de domaine. Le SFU s’en sert pour annoncer son adresse quand c’est une IP publique.',
		guide: '/guides/raspberry-pi'
	},
	{
		name: 'RCORD_PUBLIC_URL',
		service: 'rcord-server',
		group: 'reseau',
		fallback: 'vide',
		rule: 'Origine `https://` de l’instance, sans chemin (`http://` admis seulement sur `localhost`, `127.0.0.1` ou `[::1]`). Source unique des adresses de retour OAuth, du royaume OpenID de Steam, des liens des e-mails et de l’identifiant de partie de confiance des passkeys. Vide : connexions OAuth, e-mail et passkeys indisponibles.',
		guide: '/guides/passkeys-qr'
	},
	{
		name: 'RCORD_ALLOWED_ORIGINS',
		service: 'rcord-server',
		group: 'reseau',
		fallback: 'vide',
		rule: 'Origines `https://hôte[:port]` (32 au plus, séparées par des virgules) admises par CORS et à l’ouverture des WebSocket. Une origine `http://` autre que `http://localhost` ou `http://127.0.0.1` empêche le démarrage. Vide : boucle locale seulement. L’application de bureau est toujours admise.',
		guide: '/guides/caddy-https'
	},
	{
		name: 'RCORD_TRUSTED_PROXIES',
		service: 'rcord-server',
		group: 'reseau',
		fallback: 'vide',
		rule: 'Adresses ou plages CIDR (64 au plus) d’où `X-Forwarded-For` et `X-Forwarded-Proto` sont acceptés, en plus de la boucle locale, et seulement avec `RCORD_PROXY_SECRET`. Production : `127.0.0.1,::1` ; Docker : `172.31.250.1`.',
		guide: '/guides/caddy-https'
	},
	{
		name: 'RCORD_PROXY_SECRET',
		service: 'rcord-server',
		group: 'reseau',
		fallback: 'vide (tiré au hasard par `install-pi.sh`)',
		rule: '32 à 512 caractères ASCII imprimables. Le proxy l’envoie dans `X-Rcord-Proxy-Secret` ; sans lui, les en-têtes transmis sont ignorés, même depuis la boucle locale. Vide derrière un proxy d’une autre adresse (pont Docker) : toutes les requêtes reçoivent 403 `40030`.',
		secret: true,
		guide: '/guides/caddy-https'
	},
	{
		name: 'RCORD_UI_DIR',
		service: 'rcord-server',
		group: 'reseau',
		fallback: 'vide',
		rule: 'Dossier de l’interface construite (celui qui contient `index.html`). Posé, le serveur sert lui-même l’interface sur son port, avec sa CSP. Vide : API seule, Caddy sert l’interface. Un dossier sans `index.html` empêche le démarrage.',
		guide: '/guides/installation-locale'
	},
	{
		name: 'RCORD_ENV',
		service: 'rcord-server',
		group: 'reseau',
		fallback: 'vide',
		rule: '`production` (ou `prod`) : refus de démarrer sans secrets forts, même sur la boucle locale. `development`, `dev`, `local`, `test` ou vide : refus seulement hors de la boucle locale. Toute autre valeur empêche le démarrage.',
		guide: '/guides/variables'
	},
	{
		name: 'DATABASE_URL',
		service: 'rcord-server',
		group: 'donnees',
		fallback: 'sqlite://data/rcord.db?mode=rwc',
		rule: 'Base SQLite en mode WAL. Linux : `sqlite:///var/lib/rcord/rcord.db?mode=rwc`. Windows : `sqlite://C:/chemin/rcord.db?mode=rwc`. Sans cette variable, le serveur et le CLI ouvrent et migrent la base du dossier courant.',
		guide: '/guides/sauvegardes'
	},
	{
		name: 'RCORD_DATA_DIR',
		service: 'rcord-server',
		group: 'donnees',
		fallback: './data',
		rule: 'Dossier des données : avatars (`avatars/`) et sauvegardes (`backups/`).',
		guide: '/guides/sauvegardes'
	},
	{
		name: 'RCORD_ATTACHMENT_DIR',
		service: 'rcord-server',
		group: 'donnees',
		fallback: '<RCORD_DATA_DIR>/attachments',
		rule: 'Pièces jointes et miniatures.',
		guide: '/guides/sauvegardes'
	},
	{
		name: 'RCORD_MAX_UPLOAD_MB',
		service: 'rcord-server',
		group: 'donnees',
		fallback: '50',
		rule: 'Plafond d’un fichier en Mio, de 1 à 500 (une autre valeur arrête le démarrage). La taille effective est le plus petit de ce plafond et du réglage « Taille maximale d’un fichier » du Panneau Admin ; au-delà de 10 Mio, les fichiers partent par morceaux, avec reprise.'
	},
	{
		name: 'RCORD_DB_MMAP_MB',
		service: 'rcord-server',
		group: 'donnees',
		fallback: '128',
		rule: 'De 0 (désactivé) à 16 384 Mio de base projetés en mémoire par connexion SQLite. À baisser sur un Pi de 1 ou 2 Go.',
		guide: '/guides/raspberry-pi'
	},
	{
		name: 'RCORD_SESSION_TTL_SECS',
		service: 'rcord-server',
		group: 'sessions',
		fallback: '1209600',
		rule: 'Durée d’une session, 14 jours par défaut. Elle se prolonge par `POST /auth/refresh`.'
	},
	{
		name: 'RCORD_ACCESS_TOKEN_TTL_SECS',
		service: 'rcord-server',
		group: 'sessions',
		fallback: '3600',
		rule: 'Durée du jeton d’accès, de 300 à 604 800 s, jamais plus que `RCORD_SESSION_TTL_SECS`.'
	},
	{
		name: 'RCORD_REGISTRATION_MODE',
		service: 'rcord-server',
		group: 'sessions',
		fallback: 'vide',
		rule: '`open`, `invite_only` ou `closed`. Posée, elle fixe le mode d’inscription au-dessus du Panneau Admin, qui ne peut plus le changer (403 `40065`). Vide : réglage de la base.'
	},
	{
		name: 'RCORD_ADMIN_ALLOWLIST',
		service: 'rcord-server',
		group: 'sessions',
		fallback: 'vide',
		rule: 'Identifiants numériques des comptes autorisés à administrer (64 au plus, séparés par des virgules). Posée, un administrateur absent de la liste reçoit 403 `40059` sur `/admin/…`.',
		guide: '/securite'
	},
	{
		name: 'RCORD_MAX_WS_CONNECTIONS',
		service: 'rcord-server',
		group: 'sessions',
		fallback: '200',
		rule: 'Plafond de connexions gateway simultanées. Un compte humain tient 16 sockets au plus (code `4014`) ; une instance pleine répond `1013` à l’`Identify`.'
	},
	{
		name: 'RCORD_GATEWAY_HEARTBEAT_MS',
		service: 'rcord-server',
		group: 'sessions',
		fallback: '45000',
		rule: 'De 1 000 à 600 000 ms. Une connexion sans battement pendant deux intervalles est fermée (code `4009`).'
	},
	{
		name: 'RCORD_GATEWAY_EVENT_BUFFER',
		service: 'rcord-server',
		group: 'sessions',
		fallback: '1024',
		rule: 'De 16 à 65 536 événements. Une session trop en retard reçoit `Reconnect` puis le code `4010`.'
	},
	{
		name: 'RCORD_USERNAME_COOLDOWN_DAYS',
		service: 'rcord-server',
		group: 'smtp',
		fallback: '7',
		rule: 'Délai entre deux changements de nom d’utilisateur, de 0 à 365 jours.'
	},
	{
		name: 'RCORD_SCHEDULED_MESSAGES_MAX',
		service: 'rcord-server',
		group: 'donnees',
		fallback: '25',
		rule: 'Messages programmés en attente par compte, de 1 à 100 (400 `40134` au-delà).'
	},
	{
		name: 'RCORD_ATTACHMENT_URL_SECRET',
		service: 'rcord-server',
		group: 'secrets',
		fallback: 'vide',
		rule: 'Vide ou 32 octets au moins. Vide : un secret aléatoire est tiré à chaque démarrage et les liens de fichiers meurent au redémarrage.',
		secret: true
	},
	{
		name: 'RCORD_ATTACHMENT_URL_TTL_SECS',
		service: 'rcord-server',
		group: 'secrets',
		fallback: '3600',
		rule: 'De 60 à 604 800 s. Un lien de fichier vaut une à deux fois cette durée.'
	},
	{
		name: 'RCORD_TOTP_SECRET',
		service: 'rcord-server',
		group: 'secrets',
		fallback: 'vide (tiré au hasard par `install-pi.sh`)',
		rule: 'Vide ou 32 octets au moins. Source de la clé AES-256-GCM (HKDF-SHA256) qui chiffre les secrets de double authentification. Vide : la clé vient de `RCORD_VOICE_TOKEN_SECRET`. Sans aucun des deux, la double authentification ne s’active pas (503) ; si la base contient déjà un secret TOTP, le serveur refuse de démarrer.',
		secret: true,
		guide: '/securite'
	},
	{
		name: 'RCORD_METRICS_TOKEN',
		service: 'rcord-server',
		group: 'secrets',
		fallback: 'vide (tiré au hasard par `install-pi.sh`)',
		rule: '32 à 512 caractères ASCII imprimables. Jeton `Bearer` qui ouvre `/metrics`, boucle locale comprise.',
		secret: true
	},
	{
		name: 'RCORD_VOICE_TOKEN_SECRET',
		service: 'rcord-server',
		group: 'vocal',
		fallback: 'vide',
		rule: 'Vide ou 32 octets au moins, identique pour `rcord-server` et `rcord-voice`. Vide : `POST /voice/join` ne donne aucun jeton, le SFU refuse tout et la voix passe en pair-à-pair. Quand `RCORD_TOTP_SECRET` est vide, il sert aussi de source à la clé de la double authentification.',
		secret: true,
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_VOICE_TOKEN_TTL_SECS',
		service: 'rcord-server',
		group: 'vocal',
		fallback: '120',
		rule: 'Durée du jeton vocal, de 10 à 3 600 s.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_VOICE_CONTROL_ADDR',
		service: 'rcord-server',
		group: 'vocal',
		fallback: '127.0.0.1:50001',
		rule: '`ip:port` ou `nom:port` du canal de contrôle du SFU, résolu à chaque connexion. Vide : SFU désactivé.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_VOICE_PUBLIC_PORT',
		service: 'rcord-server',
		group: 'vocal',
		fallback: '50000',
		rule: 'Port média UDP annoncé aux clients.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_VOICE_BIND',
		service: 'rcord-voice',
		group: 'vocal',
		fallback: '0.0.0.0:50000',
		rule: 'Port UDP du média du SFU.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_VOICE_CONTROL_BIND',
		service: 'rcord-voice',
		group: 'vocal',
		fallback: '127.0.0.1:50001',
		rule: 'Écoute TCP du canal de contrôle. Signé par HMAC mais non chiffré : à garder sur la boucle locale ou un réseau privé.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_VOICE_PUBLIC_ADDR',
		service: 'rcord-voice',
		group: 'vocal',
		fallback: 'vide',
		rule: '`ip:port` annoncé aux navigateurs. Sans lui : `RCORD_PUBLIC_HOST` si c’est une IP publique, puis l’IP de `RCORD_VOICE_BIND`, puis celle de l’interface par défaut.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_STUN_SERVERS',
		service: 'rcord-server',
		group: 'turn',
		fallback: 'vide',
		rule: 'Quatre adresses `stun:` ou `stuns:` au plus, séparées par des virgules, transmises aux navigateurs. Aucun serveur tiers par défaut.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_TURN_URLS',
		service: 'rcord-server',
		group: 'turn',
		fallback: 'vide',
		rule: 'Quatre adresses `turn:` ou `turns:` au plus (`hôte[:port]`, `?transport=udp` ou `?transport=tcp` facultatif) d’un serveur TURN auto-hébergé. Posée sans `RCORD_TURN_SECRET` (ou l’inverse) : refus de démarrer.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_TURN_SECRET',
		service: 'rcord-server',
		group: 'turn',
		fallback: 'vide',
		rule: '32 octets au moins, le même que `static-auth-secret` de coturn. Il ne quitte jamais le serveur : chaque `POST /voice/join` reçoit un identifiant éphémère et son mot de passe HMAC-SHA1.',
		secret: true,
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_TURN_TTL_SECS',
		service: 'rcord-server',
		group: 'turn',
		fallback: '86400',
		rule: 'Validité des identifiants TURN, de 60 à 172 800 s. Elle doit couvrir la durée d’un appel.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_OAUTH_ENC_KEY',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide (tirée au hasard par `install-pi.sh`)',
		rule: 'Vide ou 32 octets au moins (`openssl rand -hex 32`). Source (HKDF-SHA256) de la clé AES-256-GCM des jetons OAuth et de la clé HMAC des `state`. Chiffre aussi la clé DPoP de Bluesky. Vide : tous les fournisseurs OAuth 2.0 et Bluesky indisponibles ; Steam et le domaine restent possibles.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_GITHUB_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant client de l’application OAuth GitHub (PKCE `S256`).',
		guide: '/guides/oauth-github'
	},
	{
		name: 'RCORD_OAUTH_GITHUB_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret client de l’application OAuth GitHub.',
		secret: true,
		guide: '/guides/oauth-github'
	},
	{
		name: 'RCORD_OAUTH_SPOTIFY_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant client de l’application Spotify. Le flux est PKCE `S256` sans secret.',
		guide: '/guides/oauth-spotify'
	},
	{
		name: 'RCORD_OAUTH_TWITCH_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant client de l’application Twitch.',
		guide: '/guides/oauth-twitch'
	},
	{
		name: 'RCORD_OAUTH_TWITCH_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret client de l’application Twitch (PKCE `S256` en plus depuis J57).',
		secret: true,
		guide: '/guides/oauth-twitch'
	},
	{
		name: 'RCORD_OAUTH_STEAM_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Clé Web API Steam, lue pour le pseudo et la date de création du compte. Steam OpenID 2.0 n’a pas d’identifiant client.',
		secret: true,
		guide: '/guides/oauth-steam'
	},
	{
		name: 'RCORD_OAUTH_RIOT_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant client de l’application Riot Sign On (RSO) approuvée par Riot.',
		guide: '/guides/oauth-riot'
	},
	{
		name: 'RCORD_OAUTH_RIOT_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret client RSO, envoyé en HTTP Basic, avec PKCE `S256`.',
		secret: true,
		guide: '/guides/oauth-riot'
	},
	{
		name: 'RCORD_OAUTH_RIOT_REGION',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'europe',
		rule: 'Grappe de l’API Account de Riot : `europe`, `americas` ou `asia`. Toute autre valeur arrête le démarrage.',
		guide: '/guides/oauth-riot'
	},
	{
		name: 'RCORD_OAUTH_YOUTUBE_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant client OAuth « Application Web » de Google Cloud, YouTube Data API v3 activée (portée `youtube.readonly`, sensible : vérification de Google pour un usage public).',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_YOUTUBE_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret client Google de la connexion YouTube.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_REDDIT_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant de l’application Reddit de type « web app » (accès à l’API soumis à l’approbation de Reddit).',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_REDDIT_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret de l’application Reddit, envoyé en HTTP Basic.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_REDDIT_USERNAME',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Nom Reddit de l’exploitant, repris dans le User-Agent exigé par Reddit (`web:rcord:<version> (by /u/<nom>)`). Un nom invalide arrête le démarrage.',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_EPIC_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant du client Epic Account Services (politique `basic_profile`). Avant la revue de marque d’Epic, seuls les membres de l’organisation peuvent se connecter.',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_EPIC_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret du client Epic, envoyé en HTTP Basic.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_BATTLENET_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant du client Battle.net (develop.battle.net).',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_BATTLENET_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret du client Battle.net, envoyé en HTTP Basic.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_BATTLENET_REGION',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'eu',
		rule: '`eu`, `us` ou `apac` ; toute autre valeur arrête le démarrage. Les trois passent par `oauth.battle.net`.',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_ROBLOX_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant de l’application OAuth 2.0 de Roblox (portées `openid profile`), limitée à quelques utilisateurs avant la revue de Roblox.',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_ROBLOX_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret de l’application Roblox.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_X_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant client OAuth 2.0 d’une application X de type « Web App » (portées `users.read tweet.read offline.access`).',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_X_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret client X, envoyé en HTTP Basic.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_TIKTOK_CLIENT_KEY',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Client key de l’application TikTok (Login Kit, portée `user.info.basic`), ouverte au public après la revue de TikTok.',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_TIKTOK_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Client secret de l’application TikTok.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_ANILIST_CLIENT_ID',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Identifiant du client API d’AniList (sans revue ; jeton d’un an sans renouvellement).',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_ANILIST_CLIENT_SECRET',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: 'Secret du client AniList.',
		secret: true,
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_OAUTH_BLUESKY_ENABLED',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'false',
		rule: '`true` active Bluesky (OAuth d’ATProto, client public sans secret). Exige `RCORD_OAUTH_ENC_KEY` et un `RCORD_PUBLIC_URL` en `https://` joignable depuis Internet : Bluesky télécharge `/api/connections/bluesky/client-metadata.json`.',
		guide: '/guides/oauth'
	},
	{
		name: 'RCORD_DNS_RESOLVER',
		service: 'rcord-server',
		group: 'oauth',
		fallback: 'vide',
		rule: '`ip` ou `ip:port` du résolveur DNS de la vérification de domaine. Vide : premier `nameserver` de `/etc/resolv.conf`, sinon vérification de domaine indisponible (cas de Windows hors `run-local.ps1`).',
		guide: '/guides/connexion-domaine'
	},
	{
		name: 'RCORD_SMTP_HOST',
		service: 'rcord-server',
		group: 'smtp',
		fallback: 'vide',
		rule: 'Relais SMTP d’envoi. Vide : aucun e-mail, l’instance fonctionne sans. Exige `RCORD_PUBLIC_URL`, seule source des liens des e-mails.',
		guide: '/guides/smtp'
	},
	{
		name: 'RCORD_SMTP_PORT',
		service: 'rcord-server',
		group: 'smtp',
		fallback: '587',
		rule: '587 en STARTTLS ou 465 en TLS direct. Le port 25 est refusé au démarrage.',
		guide: '/guides/smtp'
	},
	{
		name: 'RCORD_SMTP_USER',
		service: 'rcord-server',
		group: 'smtp',
		fallback: 'vide',
		rule: 'Identifiant du relais. À poser avec `RCORD_SMTP_PASS`, ou aucun des deux.',
		guide: '/guides/smtp'
	},
	{
		name: 'RCORD_SMTP_PASS',
		service: 'rcord-server',
		group: 'smtp',
		fallback: 'vide',
		rule: 'Mot de passe du relais. À garder dans `rcord.env` (droits 600), jamais dans un dépôt.',
		secret: true,
		guide: '/guides/smtp'
	},
	{
		name: 'RCORD_SMTP_FROM',
		service: 'rcord-server',
		group: 'smtp',
		fallback: 'vide',
		rule: 'Expéditeur, par exemple `rcord <rcord@exemple.fr>`. Obligatoire quand `RCORD_SMTP_HOST` est posé.',
		guide: '/guides/smtp'
	},
	{
		name: 'RCORD_SMTP_TLS',
		service: 'rcord-server',
		group: 'smtp',
		fallback: 'starttls',
		rule: '`starttls` ou `tls`. `none` est refusé : le mot de passe du relais ne circule jamais en clair.',
		guide: '/guides/smtp'
	},
	{
		name: 'RCORD_GIF_PROVIDER',
		service: 'rcord-server',
		group: 'gif',
		fallback: 'vide',
		rule: '`giphy` (avec `RCORD_GIF_API_KEY`) ou `json` (source auto-hébergée, `RCORD_GIF_JSON_URL`). Vide : recherche dans la bibliothèque de l’instance seulement. Autre valeur : refus de démarrer.'
	},
	{
		name: 'RCORD_GIF_API_KEY',
		service: 'rcord-server',
		group: 'gif',
		fallback: 'vide',
		rule: 'Clé de l’API GIPHY.',
		secret: true
	},
	{
		name: 'RCORD_GIF_JSON_URL',
		service: 'rcord-server',
		group: 'gif',
		fallback: 'vide',
		rule: 'Adresse `https://` d’un point de recherche qui répond `{"results":[{"id","title","url","preview_url","width","height"}]}` aux paramètres `q` et `limit`. Les médias passent par la garde anti-SSRF : aucune adresse privée, aucune dérogation.'
	},
	{
		name: 'RCORD_GIF_JSON_MEDIA_HOSTS',
		service: 'rcord-server',
		group: 'gif',
		fallback: 'vide',
		rule: 'Hôtes (8 au plus) d’où la source JSON peut servir ses médias, en plus de l’hôte de `RCORD_GIF_JSON_URL`.'
	},
	{
		name: 'RCORD_GIF_LIBRARY',
		service: 'rcord-server',
		group: 'gif',
		fallback: 'members',
		rule: 'Qui peut importer dans la bibliothèque GIF : `members`, `admins` ou `off` (403 `40104`). Recherche et lecture restent ouvertes à tous.'
	},
	{
		name: 'RCORD_SUPER_REACTIONS_PER_HOUR',
		service: 'rcord-server',
		group: 'messages',
		fallback: '20',
		rule: 'Super Réactions permises par personne et par heure glissante, de 0 à 500 (`0` les désactive, 403 `40141`). Chaque serveur peut l’abaisser ; au-delà, 400 `40140`. Les robots ne peuvent pas en envoyer.'
	},
	{
		name: 'RCORD_OFFICIAL_BOT_PROVISION',
		service: 'rcord-server',
		group: 'nex',
		fallback: 'actif',
		rule: '`0`, `false`, `off` ou `non` empêchent `rcord-server` de créer et de désigner l’application « Nex » au démarrage.',
		guide: '/guides/nex'
	},
	{
		name: 'RCORD_OFFICIAL_BOT_AUTOSTART',
		service: 'rcord-server',
		group: 'nex',
		fallback: 'actif (`0` dans `rcord-server.service`)',
		rule: 'Mêmes valeurs. Coupé, `rcord-server` ne lance pas Nex lui-même : sous systemd, `nex-rcord.service` s’en charge.',
		guide: '/guides/nex'
	},
	{
		name: 'RCORD_NEX_DIR',
		service: 'rcord-server',
		group: 'nex',
		fallback: 'vide',
		rule: 'Dossier de Nex. Vide : `bots/nex-rcord` cherché depuis le dossier courant, puis depuis le binaire.',
		guide: '/guides/nex'
	},
	{
		name: 'RCORD_STOCKFISH_PATH',
		service: 'rcord-server',
		group: 'jeux',
		fallback: 'vide',
		rule: 'Chemin du binaire Stockfish pour les bots d’échecs de 1350 à 2400 Elo. Vide : `stockfish` est cherché dans le `PATH`, puis dans `/usr/games` et `/usr/local/bin`. Un chemin qui ne désigne pas un fichier désactive ces niveaux.',
		guide: '/guides/stockfish'
	},
	{
		name: 'RCORD_CHESS_REVIEW_CONCURRENCY',
		service: 'rcord-server',
		group: 'jeux',
		fallback: '1',
		rule: 'Bilans de partie d’échecs analysés en même temps, de 1 à 4. Les autres attendent leur tour ; au-delà de 4 bilans en cours ou en attente pour une même personne, 400 `40146`, et de 16 sur l’instance, 400 `40145`. Hors bornes : le serveur ne démarre pas.',
		guide: '/guides/stockfish'
	},
	{
		name: 'RCORD_CHESS_REVIEW_DEPTH',
		service: 'rcord-server',
		group: 'jeux',
		fallback: '14',
		rule: 'Profondeur maximale par position d’un bilan « Rapide », de 4 à 24 ; « Approfondi » ajoute 6, 24 au plus. Hors bornes : le serveur ne démarre pas.',
		guide: '/guides/stockfish'
	},
	{
		name: 'RCORD_CHESS_REVIEW_MOVETIME_MS',
		service: 'rcord-server',
		group: 'jeux',
		fallback: '120',
		rule: 'Temps de calcul maximal par demi-coup d’un bilan « Rapide », de 20 à 2 000 ms ; « Approfondi » le multiplie par 4, 2 000 ms au plus. Hors bornes : le serveur ne démarre pas.',
		guide: '/guides/stockfish'
	},
	{
		name: 'RCORD_MARKETPLACE_ENABLED',
		service: 'rcord-server',
		group: 'mods',
		fallback: 'true',
		rule: 'Ouvre le Marketplace communautaire de l’instance (`true` ou `false`, une autre valeur arrête le démarrage). À `false`, le catalogue, la publication, les avis et les téléchargements répondent 403 (code `40154`) ; la liste des révocations reste servie à chaque client, pour qu’un mod révoqué soit encore coupé partout.'
	},
	{
		name: 'RCORD_MARKETPLACE_ALLOW_JS_PLUGINS',
		service: 'rcord-server',
		group: 'mods',
		fallback: 'true',
		rule: 'Accepte les plugins JavaScript isolés sur le Marketplace (`true` ou `false`). À `false`, un plugin est refusé à la publication et au téléchargement (403, code `40154`) ; thèmes et packs de sons restent ouverts. Un plugin attend toujours la relecture d’un administrateur, quelle que soit cette variable.'
	},
	{
		name: 'RCORD_MARKETPLACE_REQUIRE_APPROVAL',
		service: 'rcord-server',
		group: 'mods',
		fallback: 'false',
		rule: 'À `true`, les thèmes et packs de sons attendent eux aussi la relecture d’un administrateur avant d’être publiés. À `false`, ils sont publiés dès que la vérification automatique de l’archive les accepte.'
	},
	{
		name: 'RCORD_MARKETPLACE_MAX_MODS_PER_USER',
		service: 'rcord-server',
		group: 'mods',
		fallback: '20',
		rule: 'Nombre de mods qu’un compte peut avoir sur le Marketplace, de 1 à 500 ; au-delà, 403 (code `40155`). Hors bornes : le serveur ne démarre pas.'
	},
	{
		name: 'RCORD_MARKETPLACE_PUBLISH_PER_DAY',
		service: 'rcord-server',
		group: 'mods',
		fallback: '10',
		rule: 'Envois de mods ou de versions par compte et par 24 heures glissantes, de 1 à 200 ; au-delà, 403 (code `40155`). S’y ajoute un plafond fixe de 5 envois par heure, compté même pour une archive refusée. Hors bornes : le serveur ne démarre pas.'
	},
	{
		name: 'RCORD_URL',
		service: 'rcord-cli',
		group: 'reseau',
		fallback: 'http://127.0.0.1:8080',
		rule: 'Adresse de l’API pour `rcord-cli` (équivalent de `--url`, placé avant la sous-commande).'
	},
	{
		name: 'RCORD_TLS_MODE',
		service: 'scripts',
		group: 'scripts',
		fallback: 'acme',
		rule: 'Lu par `install-pi.sh` seulement : `acme` (Caddy et un nom de domaine public) ou `tailscale` (certificat de `tailscale cert`).',
		guide: '/guides/raspberry-pi'
	},
	{
		name: 'RCORD_UFW_INTERFACE',
		service: 'scripts',
		group: 'scripts',
		fallback: 'vide',
		rule: 'Lu par `ufw-rules.sh` seulement : interface sur laquelle ouvrir 443 et le port média (`tailscale0` pour une instance joignable seulement par le tailnet). Vide : toutes.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_ALLOW_HTTP',
		service: 'scripts',
		group: 'scripts',
		fallback: 'vide',
		rule: 'Lu par `ufw-rules.sh` seulement : `1` ouvre le port 80 (défi HTTP-01 et redirection de `http://` vers `https://`). Fermé par défaut.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_SSH_PORT',
		service: 'scripts',
		group: 'scripts',
		fallback: '22',
		rule: 'Lu par `ufw-rules.sh` seulement : port SSH à laisser ouvert, limité en débit.',
		guide: '/guides/vocal-turn-pare-feu'
	},
	{
		name: 'RCORD_BACKUP_KEEP',
		service: 'scripts',
		group: 'scripts',
		fallback: '7',
		rule: 'Lu par `backup.sh` seulement : nombre de sauvegardes gardées, entier positif.',
		guide: '/guides/sauvegardes'
	},
	{
		name: 'RCORD_BACKUP_COPY_TO',
		service: 'scripts',
		group: 'scripts',
		fallback: 'vide',
		rule: 'Lu par `backup.sh` seulement : dossier où recopier chaque sauvegarde.',
		guide: '/guides/sauvegardes'
	},
	{
		name: 'RUST_LOG',
		service: 'rcord-server',
		group: 'journal',
		fallback: 'info',
		rule: 'Filtre des journaux (`tracing`), lu aussi par `rcord-voice`.'
	}
];
