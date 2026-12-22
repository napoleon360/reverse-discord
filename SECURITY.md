# Sécurité de rcord

rcord est une plateforme de discussion auto-hébergée, pensée pour un Raspberry Pi 4 tenu par une seule personne (l’hébergeur). Ce document décrit le modèle de sécurité réellement codé, la façon de déployer une instance durcie et la manière de signaler une vulnérabilité.

## Modèle de menace

- L’hébergeur a un accès physique ou SSH à la machine et au fichier SQLite. Lui seul décide qui administre l’instance.
- Les membres et les inconnus parlent au serveur uniquement par l’API HTTP et le gateway WebSocket, à travers un proxy HTTPS (Caddy) hors de la boucle locale.
- Un compte peut être visé par une attaque en ligne (devinette de mot de passe, vol de jeton, XSS ou CSRF depuis un autre site) ; un Pi 4 peut être visé par une attaque par épuisement (hachage Argon2, disque).
- Hors périmètre : une compromission de la machine hôte elle-même, du compte système qui fait tourner `rcord-server`, ou du proxy TLS.

## Administration de l’instance : l’hôte seulement

- Aucun compte ne devient administrateur tout seul : le premier inscrit est un membre comme les autres. La variable `RCORD_INITIAL_ADMIN` des versions antérieures est ignorée (le serveur journalise un avertissement si elle est encore posée).
- Aucune route HTTP n’accorde ni ne retire `is_instance_admin`. Tout corps JSON qui contient au premier niveau `is_admin`, `is_instance_admin`, `is_system` ou `system` est refusé en 403 (`code` 40060) avant d’atteindre la route ; les corps sensibles (`RegisterRequest`, `AdminUserPatch`, `SudoRequest`, `RefreshRequest`, réglages Découvrir) refusent en plus tout champ inconnu (422).
- Promotion et révocation : uniquement par `rcord-cli admin promote <nom> --yes` et `rcord-cli admin demote <nom> --yes`, lancés sur l’hôte avec l’environnement du serveur (accès disque à la base). Sans `--yes`, la commande demande de retaper le nom dans un terminal et refuse hors terminal. Chaque appel laisse une entrée `host` dans le journal de sécurité.
- Double verrou facultatif : `RCORD_ADMIN_ALLOWLIST=<id>,<id>` (identifiants numériques des comptes). S’il est posé, un compte marqué administrateur en base mais absent de la liste est refusé en 403 (`code` 40059, `ADMIN_NOT_ALLOWLISTED`) et n’apparaît plus comme administrateur dans `READY` ni dans `GET /users/@me/account`.
- Double authentification obligatoire : toute route `/api/v1/admin/*` (et `/metrics` par jeton de session) répond 403 `code` 40057, message `ADMIN_2FA_REQUIRED: …`, tant que le compte n’a pas activé TOTP. L’interface affiche un écran qui propose de l’activer. Il n’existe aucune dérogation, pas même pour les tests : les tests de bout en bout activent TOTP par les routes normales.
- Mode sudo : `POST /api/v1/auth/sudo` avec `{ "password" }` ou `{ "totp_code" }` ouvre une fenêtre de 10 minutes sur la session courante. Sans elle, les actions destructrices d’administration (désactivation d’un compte, réinitialisation de mot de passe, fermeture des sessions d’un compte, suppression d’un serveur, purge, réglages de l’instance, confidentialité, réglages de l’IA locale de l’instance, annonce générale) répondent 403 `code` 40058 (`SUDO_REQUIRED`) ; l’interface ouvre alors une invite et rejoue l’action. Les actions critiques du compte (changement de mot de passe, désactivation de la 2FA, régénération des codes de secours, suppression du compte) acceptent soit le mot de passe actuel dans le corps, soit une fenêtre sudo ouverte. Les échecs de `/auth/sudo` partagent le verrouillage progressif et le compteur des codes TOTP.
- Journal de sécurité : table `admin_security_log`. Il reçoit chaque action d’administration réussie (méthodes autres que `GET`), chaque refus 401 ou 403 sur `/api/v1/admin/*` (30 refus par minute et par adresse au plus) et chaque promotion ou révocation par l’hôte, avec l’heure, l’adresse IP complète, le user-agent, le compte et la route (code d’invitation masqué). Il est borné à 20 000 entrées et purgé après 90 jours. Lecture : `GET /api/v1/admin/security-log`, `rcord-cli admin security-log`, section « Journal de sécurité » du Panneau Admin.

## Authentification

- Mots de passe : 12 à 128 caractères ; refus des mots de passe courants (liste intégrée, variantes à chiffres en tête ou en queue et en leetspeak comprises), répétitifs ou prévisibles (moins de 5 caractères distincts, motif répété, suite de caractères, rangée de clavier) et de ceux qui reprennent le nom d’utilisateur (400 `code` 40062). Les comptes existants gardent leur mot de passe jusqu’au prochain changement.
- Argon2id : deux vérifications au plus en parallèle et une file de six requêtes au plus, attendue 3 secondes ; au-delà, refus immédiat 503 `code` 50004 avec `Retry-After: 2`. Une vague de connexions ne peut pas saturer le Pi.
- Anti-énumération : une connexion refusée répond toujours 401 `{"code":40061,"message":"Identifiants invalides"}`, que le compte existe ou non ; pour un nom inconnu, le serveur calcule un hachage factice. Il n’existe pas de route de demande de réinitialisation de mot de passe (aucun courriel n’est géré) : la réinitialisation passe par un administrateur.
- Verrouillage progressif : par compte (nom saisi, existant ou non) et, à part, par appareil connu (jeton d’appareil de J15). Après 5 échecs consécutifs, toute tentative est refusée avant Argon2 (429 `code` 40064, `Retry-After`) pendant 30 s, puis 60, 120… jusqu’à 15 minutes ; un succès remet le compteur à zéro, l’oubli intervient après 24 h sans échec. Au cinquième échec, le titulaire reçoit une alerte « Tentatives de connexion bloquées » dans son fil officiel `rcord`. Un appareil déjà connu du titulaire a son propre compteur : un inconnu qui s’acharne ne bloque pas le titulaire sur ses appareils habituels.
- Les codes de double authentification faux donnés à la connexion (mot de passe juste) comptent dans le même verrouillage progressif que les mots de passe faux, en plus du compteur TOTP du compte (10 échecs par 15 minutes, partagé avec la désactivation et la régénération des codes).
- Limites par adresse : `POST /auth/login`, `/auth/sudo` et `/auth/totp/*` partagent un seau de 30 requêtes par adresse (une de plus toutes les 10 s) ; `/auth/register` a son propre seau et cinq essais par nom et par 10 minutes ; `/auth/refresh` a le sien (120, deux de plus par seconde), pour qu’une salle entière derrière une même adresse puisse rafraîchir ses sessions.
- Secrets TOTP chiffrés en AES-256-GCM (clé `RCORD_TOTP_SECRET`), codes rejoués refusés, codes de secours hachés.

## Sessions et jetons

- Jetons opaques de 256 bits ; seule leur empreinte SHA-256 est stockée.
- Jeton d’accès : 1 heure par défaut (`RCORD_ACCESS_TOKEN_TTL_SECS`, 300 s à 7 jours, jamais plus que la session). Jeton de rafraîchissement : durée de la session (`RCORD_SESSION_TTL_SECS`, 14 jours par défaut), prolongée à chaque rotation.
- Rotation stricte : `POST /api/v1/auth/refresh` consomme le jeton de rafraîchissement présenté et en émet un nouveau, avec un nouveau jeton d’accès, dans la même session (la famille). Rejouer un jeton déjà consommé révoque aussitôt toute la famille, ferme ses sockets et envoie l’alerte « Session fermée : jeton volé détecté » dans le fil officiel.
- Transport du jeton de rafraîchissement : cookie `rcord_refresh` `HttpOnly; SameSite=Strict; Path=/api/v1/auth; Max-Age=<session>` et `Secure` dès que la requête arrive en HTTPS (`X-Forwarded-Proto: https` d’un proxy de confiance). L’interface servie par le serveur ne garde pas ce jeton en JavaScript ; l’application de bureau et les outils qui parlent à une autre origine reçoivent aussi le jeton dans le corps, car un cookie `SameSite=Strict` ne leur serait jamais renvoyé.
- Une erreur passagère du rafraîchissement (réseau coupé, 429, 5xx) ne ferme pas la session : le serveur n’efface le cookie que pour un jeton refusé (403 `40067`), et l’interface réessaie (requête signalée « serveur injoignable », nouvel essai du minuteur dans 30 s, du gateway dans 10 s).
- Dix sessions actives au plus par compte : au-delà, la plus ancienne est révoquée.
- Un changement de mot de passe, l’activation ou la désactivation de la double authentification révoquent toutes les autres sessions.
- Anti-CSRF : toute requête mutante (`POST`, `PUT`, `PATCH`, `DELETE`) sur `/api/v1` qui porte un en-tête `Origin` doit venir d’une origine de `RCORD_ALLOWED_ORIGINS`, de l’application de bureau ou du même hôte, sinon 403 `code` 40066. Une requête sans `Origin` (CLI, SDK, robots) n’est pas concernée : elle ne peut pas venir d’un navigateur trompé.

## Démarrage et réseau

- Fail-closed : si l’écoute HTTP n’est pas sur la boucle locale, ou si `RCORD_ENV=production`, `rcord-server` refuse de démarrer quand `RCORD_TOTP_SECRET` ou `RCORD_VOICE_TOKEN_SECRET` (clé de signature des jetons vocaux) est absent, vide, plus court que 32 octets, garde une valeur d’exemple ou paraît prévisible (moins de 12 caractères distincts ou moins de 160 bits d’entropie estimée) ; `RCORD_ATTACHMENT_URL_SECRET`, s’il est posé, suit la même règle. Générer chaque secret par `openssl rand -hex 32` (c’est ce que font `deploy/install-pi.sh` et `tools/scripts/run-local.ps1`).
- En-têtes sur toutes les réponses : `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Permissions-Policy` (caméra, micro et capture d’écran pour la page elle-même seulement ; géolocalisation, paiement, USB, série, HID, MIDI, capteurs, Topics refusés), `Cross-Origin-Opener-Policy: same-origin`, CSP stricte, et `Strict-Transport-Security: max-age=31536000` en HTTPS. Le `Caddyfile` envoie les mêmes.
- HTTP en clair refusé hors de la boucle locale (J15), origines `https://` seulement, proxys de confiance authentifiés par `RCORD_PROXY_SECRET`.

## Inscriptions

- `RCORD_REGISTRATION_MODE=open|invite_only|closed` fixe le mode depuis la configuration de l’hôte ; il l’emporte sur le réglage de la base, `GET /instance` renvoie le mode effectif et `registration_locked: true`, et `PATCH /admin/settings` refuse tout changement de mode (403 `code` 40065).
- Codes d’invitation d’instance : nombre d’utilisations et date d’expiration, créés par le Panneau Admin ou sur l’hôte par `rcord-cli admin invite --max-uses <n> --ttl-secs <s>`.
- Noms réservés (`rcord`, `echo`, `system`, `système`, `officiel`, `official`, `admin`, `moderator`, `clyde` et les variantes de marque) refusés en 400 `code` 40056 à l’inscription, pour le nom affiché, le pseudo par serveur, les applications et robots, et les webhooks (nom et nom d’auteur par message), malgré la casse, les accents, les séparateurs, les caractères invisibles, la pleine chasse, les lettres mathématiques, cerclées, en petites capitales ou en exposant, les lettres grecques, cyrilliques, cherokee et lisu qui leur ressemblent, et les confusions `rn`/`m`, `cl`/`d`, `1`/`l`/`I`.

## Stockage

- Quota par compte (`storage_quota_bytes` du compte, sinon `default_storage_quota_bytes`) : pièces jointes, plus avatars, bannières et avatars par serveur du compte, icônes et bannières des serveurs qu’il possède, avatars des robots de ses applications et icônes de ses groupes. Quota global (`instance_storage_quota_bytes`) : tous les fichiers stockés, images des applications et vignettes comprises, mesurés sur le disque (mesure gardée 5 minutes et tenue à jour à chaque écriture). Refus 413 `code` 40063.
- Nettoyage : la purge périodique retire les fichiers orphelins des pièces jointes, avatars, sons, emojis, vignettes et, depuis J34, images des applications qui ne sont plus référencées (une heure après leur dernière écriture).

## Déploiement durci

Dans `/etc/rcord/rcord.env` (systemd) ou `.env` (Docker), fichiers lisibles par root seulement :

```sh
RCORD_ENV=production
RCORD_HTTP_BIND=127.0.0.1:8080
RCORD_PUBLIC_HOST=chat.example.org
RCORD_ALLOWED_ORIGINS=https://chat.example.org
RCORD_TRUSTED_PROXIES=127.0.0.1
RCORD_PROXY_SECRET=<openssl rand -hex 32>
RCORD_TOTP_SECRET=<openssl rand -hex 32>
RCORD_VOICE_TOKEN_SECRET=<openssl rand -hex 32>
RCORD_ATTACHMENT_URL_SECRET=<openssl rand -hex 32>
RCORD_REGISTRATION_MODE=invite_only
RCORD_ADMIN_ALLOWLIST=<identifiant de votre compte>
```

1. Servir l’instance en HTTPS par Caddy (`deploy/caddy/Caddyfile`, TLS 1.3, redirection HTTP vers HTTPS, HSTS).
2. S’inscrire avec un code d’invitation (`rcord-cli admin invite --max-uses 1 --ttl-secs 3600`), puis activer la double authentification dans Paramètres → Mon compte.
3. Se promouvoir sur l’hôte : `sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin promote <nom> --yes'`, puis poser son identifiant dans `RCORD_ADMIN_ALLOWLIST` et redémarrer `rcord-server`.
4. Relire régulièrement le journal de sécurité (`rcord-cli admin security-log --limit 50`).

## Remédiation de l’audit J47a (J47d)

L’audit offensif de J47a (`docs/audit-securite.md`) a été corrigé pour tous ses constats élevés et moyens et pour les faibles prioritaires ; l’état de chaque constat est tenu dans `ETAT_PROJET.md` (sections 8 et 9). Points visibles de l’exploitation :

- Toute route d’administration qui modifie l’instance exige une confirmation sudo fraîche ; suspendre un compte arrête aussi ses robots.
- Gateway : salle d’attente de 8 sockets non identifiées par réseau, 3 s pour s’identifier, 16 sockets par compte humain ; `RCORD_MAX_WS_CONNECTIONS` reste le plafond global.
- Connexion : verrou par compte, essais parallèles réservés avant Argon2, noms inconnus limités pour toute l’instance (503 `50004`), seau par réseau sur la connexion et l’inscription ; le journal de sécurité ne garde qu’un quart de refus anonymes.
- Images : les en-têtes GIF et WebP sont relus avant tout décodage ; une bombe de décompression est refusée en quelques millisecondes.
- Quotas : la taille d’un envoi est réservée avant la relecture des quotas ; trois envois simultanés par compte.
- Noms d’utilisateur : unicité après NFKC et repli de casse (`Kevin` et le même nom écrit avec le signe kelvin U+212A ne font qu’un) ; les homographes d’écritures différentes (cyrillique) ne sont pas couverts.
- SDK : le jeton d’un robot ne part qu’en `https://`, `wss://` ou vers la boucle locale, sans suivre de redirection.

## Applications embarquées (J52)

Une application tierce s’affiche dans une iframe du client web ; elle est traitée comme du code hostile. Référence : `docs/protocol/activities.md`.

- Approbation préalable : une application est désactivée par défaut. Son adresse d’entrée doit être en `https://`, sur un nom public, sans port, sans identifiants `user:pass@` et sans fragment ; le nom est résolu et refusé s’il mène à une adresse privée, de boucle locale, de lien local ou de métadonnées. L’administrateur de l’instance approuve l’adresse exacte (fenêtre sudo) ; la changer renvoie l’application en attente, la révoquer ferme ses sessions.
- CSP du client web : `frame-src` garde `https://www.youtube-nocookie.com` et ne reçoit que l’origine `https://` exacte de chaque application approuvée (32 au plus). Une origine non approuvée ou révoquée est bloquée par le navigateur ; un test e2e et le scénario Chrome le vérifient. C’est `rcord-server` qui pose cette politique : derrière Caddy, les documents de l’interface doivent passer par lui (`deploy/caddy/Caddyfile`, `RCORD_UI_DIR`), sinon la politique statique de Caddy s’applique et aucune application tierce ne se charge.
- Client de bureau : la CSP de `rcord.exe` est figée à la compilation et n’admet aucune origine tierce. Choix retenu : les applications embarquées sont réservées au client web, `rcord.exe` affiche un message qui y renvoie, les activités natives marchent partout. `frame-src https:` aurait ouvert le bureau à tout site ; il n’a pas été retenu.
- Isolation : `sandbox="allow-scripts allow-forms allow-pointer-lock"`, jamais `allow-same-origin`, `allow-top-navigation` ni `allow-popups-to-escape-sandbox` ; `referrerpolicy="no-referrer"` ; `allow="autoplay"` seulement. L’application a l’origine opaque `"null"` : ni cookie, ni stockage, ni accès au DOM ou aux requêtes de rcord.
- Pont : l’origine étant opaque, l’hôte ne la vérifie pas. Il exige sur chaque message `event.source === iframe.contentWindow` et un jeton de 256 bits tiré par `crypto.getRandomValues` à chaque montage, transmis dans le fragment `#` de l’adresse (jamais dans la query ni un en-tête) et comparé à temps constant. Tout autre message est ignoré sans réponse ; 60 messages par seconde et 32 Kio par message au plus.
- Données exposées : le contexte est une liste blanche (session, salon courant, participants avec pseudo, avatar et rôle, langue, thème). Jamais le jeton rcord, les cookies, les autres serveurs ou MP, l’adresse électronique ni une clé E2EE. Pas d’activité dans une conversation secrète.
- Identité côté serveur de l’application : code de 256 bits, 60 s, usage unique, émis après accord explicite de la personne et échangé par le jeton de robot de l’application contre une assertion d’identité. Aucun jeton d’accès n’est remis à l’application.
- Limite assumée : une application approuvée voit le pseudo et l’avatar des participants de sa session et peut charger ses propres ressources depuis son origine (l’adresse IP des participants lui est donc visible, comme pour tout site visité). L’approbation vaut confiance pour cela ; elle se retire à tout moment.

## Conversations secrètes v3 (J59b)

Référence du protocole : `docs/protocol/rest-api.md`, partie « Conversations secrètes v3 ». Le serveur ne voit que du chiffré et des métadonnées : qui écrit à qui, quand, depuis quel appareil, et la taille des messages.

- Identité : une clé ECDH P-256 d’échange et une clé ECDSA P-256 de signature, créées extractibles une seule fois, enveloppées par la phrase de récupération (PBKDF2-SHA256, 600 000 itérations au moins, plancher vérifié à l’import) puis réimportées non extractibles. Sans phrase, l’interface prévient que l’identité ne pourra pas être récupérée. Changer la phrase exige l’ancienne.
- Appareils : chaque appareil a sa propre clé ECDH, publiée dans une liste signée par la clé de signature. Le serveur vérifie la signature, l’identifiant de chaque appareil et une version strictement croissante ; le client revérifie tout et refuse une version plus ancienne que la plus haute déjà vue pour la même clé de signature. 5 appareils au plus.
- Pré-clés : une pré-clé signée par appareil, renouvelée tous les 7 jours ; sa clé privée est effacée de l’appareil 14 jours après son remplacement, à la première maintenance qui suit, et 30 pré-clés à usage unique, complétées sous 10. Chacune est tirée au hasard dans le stock et n’est remise qu’une fois ; son numéro est lui aussi tiré au hasard par l’appareil. Sans stock, la pré-clé signée sert seule.
- Messages : X3DH puis Double Ratchet par paire d’appareils, y compris vos autres appareils ; un contenu AES-256-GCM par message, sa clé enveloppée pour chaque appareil ; l’en-tête de session entre dans les données associées. Clés sautées : 1 000 par chaîne, 5 000 par session. Un rejeu est refusé avant tout déchiffrement grâce aux empreintes gardées sur l’appareil.
- Changement d’identité d’un correspondant : envoi bloqué jusqu’à votre confirmation. Ajout ou retrait d’un de ses appareils : alerte « Nouvel appareil pour … » ou « Un appareil de … a été retiré », gardée après F5 jusqu’à « J’ai pris connaissance », sans blocage. Sans paquet de clés valide pour un appareil destinataire, l’envoi est refusé ; il n’y a jamais de repli vers l’ancien format.
- Débits : liste d’appareils 30 par heure, pré-clés 60 par heure, paquets de clés 30 par 10 minutes par demandeur et 10 par 10 minutes par paire, lectures des clés et listes d’autrui 120 par minute.
- Limite assumée : le texte déchiffré est gardé dans IndexedDB (`rcord-e2ee-v3`) pour réafficher l’historique, puisque chaque clé de message ne sert qu’une fois. Il est effacé à la suppression du message reçue en direct, à l’expiration d’un message éphémère (au démarrage suivant) et après un envoi refusé ; le texte d’un envoi resté sans réponse est gardé 30 jours au plus, pour le relire si le message était bien parti ; un message supprimé pendant que l’appareil était hors ligne reste lisible localement jusqu’à l’effacement des données du navigateur.
- Limite assumée : retirer un appareil est un retrait souple. L’appareil retiré garde la clé de signature et peut se réinscrire ; vos correspondants voient alors l’alerte « Nouvel appareil ». Pour l’exclure pour de bon, créez une nouvelle identité.
- Limite assumée : les pré-clés à usage unique ne sont pas signées. Un voleur de jeton de session peut en publier de fausses et rendre illisibles les premiers messages envoyés à cet appareil, sans pouvoir les déchiffrer (il lui manque les clés privées de l’appareil).
- Limite assumée : un correspondant de conversation secrète peut demander des paquets de clés de vos appareils (10 par 10 minutes). Il n’y lit plus combien de sessions d’autres personnes ont ouvertes, sauf si votre appareil n’est pas à jour (ses numéros montent encore) ou s’il vide le stock d’un appareil hors ligne. Le numéro de la pré-clé signée augmente à chaque renouvellement : il dit combien de fois l’appareil l’a renouvelée. Détail et mesures : `docs/audit-securite.md`, SEC-049.
- Limite assumée : un script injecté dans l’origine peut se servir des clés non extractibles tant qu’il s’exécute, sans pouvoir les exporter.

## Plugins JavaScript isolés (J59-HS-b)

Un plugin est du code tiers que l’utilisateur installe sur son appareil ; il est traité comme hostile. Modèle de menace et preuves : `docs/audit-securite.md`, section 5.

- Jamais dans la fenêtre de rcord : une iframe `sandbox="allow-scripts"` par plugin (ni `allow-same-origin`, ni navigation du haut, ni fenêtres, formulaires, modales, téléchargements ou verrouillage du pointeur), `allow` qui refuse toutes les fonctions sensibles, `referrerpolicy="no-referrer"`. Le code tourne dans un Worker créé dans cette iframe, pour qu’une boucle infinie ne fige pas l’interface.
- Document servi par `GET /plugin-sandbox` (web) ou le schéma `rcord-sandbox` (bureau), avec sa propre CSP : `default-src 'none'`, script par empreinte SHA-256, `worker-src blob:`, `connect-src 'none'`, `img-src`, `media-src`, `style-src`, `font-src`, `frame-src`, `object-src`, `form-action` et `base-uri` à `'none'`, `frame-ancestors` limité à rcord, `sandbox allow-scripts`. La CSP de l’interface ne gagne que `frame-src 'self'` (bureau : les deux origines fixes du schéma) ; ni `unsafe-inline` ni `unsafe-eval`.
- Amorce durcie avant le code du plugin : `RTCPeerConnection`, `webkitRTCPeerConnection`, `RTCDataChannel`, `WebSocket`, `WebSocketStream`, `WebTransport`, `EventSource`, `fetch`, `XMLHttpRequest`, `BroadcastChannel`, `Worker`, `SharedWorker`, `WebAssembly`, `Notification`, `importScripts`, `caches`, `navigator.sendBeacon` et voisins remplacés par `undefined` non configurable, sur l’objet global et ses prototypes ; l’amorce refuse de démarrer si l’origine n’est pas opaque ou si IndexedDB ne lève pas `SecurityError`. `postMessage` est retiré du Worker : le plugin ne parle que par l’objet `rcord` gelé.
- Pont : fenêtre émettrice, origine `null`, jeton de 256 bits tiré à chaque démarrage, schéma strict par méthode, permission accordée, 30 appels par seconde, 64 Ko par message. Aucune méthode ne lit ni n’envoie de message, ne touche une clé, une session ou un réglage de sécurité ; les surfaces sont des arbres JSON déclaratifs rendus par Svelte sans `{@html}`, toujours signés du nom du plugin.
- Chien de garde : battement toutes les 500 ms ; iframe détruite et plugin mis en quarantaine (gardée après redémarrage) s’il ne répond plus pendant 2 s, plante deux fois de suite, dépasse 30 appels par seconde ou envoie plus de 64 Ko.
- Chute de la page : si l’onglet plante pendant que des plugins tournent, aucun d’eux ne repart au rechargement. Ils sont mis en quarantaine avec leur motif, tous ensemble, car rien ne dit lequel est en cause ; l’alerte les nomme et conseille de les relancer un par un. Une marque écrite avant chaque démarrage de plugin est retirée à toute fin ordinaire (rechargement, fermeture, autre adresse) ; un navigateur tué, une session restaurée, un onglet mis en sommeil, dupliqué ou ouvert par un autre ne sont pas pris pour une chute, parce que la marque ne vaut que dans la fenêtre qui l’a écrite. La fenêtre est reconnue par son nom (`window.name`) : un identifiant tiré au hasard à chaque chargement, qui ne désigne pas rcord. Dans Chrome, une adresse tapée dans le même onglet laisse le site suivant le lire ; un lien, non.
- Consentement protégé (`data-rcord-protected`) avec permissions en français, niveau, empreinte et code lisible ; nom, auteur et description du manifeste refusés s’ils portent un caractère de direction (U+061C, U+200E, U+200F, U+202A à U+202E, U+2066 à U+2069), qui déplacerait les mots de rcord autour du nom ; dans le texte affiché des surfaces des plugins (alerte de quarantaine, notification, avis de l’onglet Plugins, menu `/`, réponses, légende des panneaux) et dans la fenêtre d’installation, les avis et le badge « Masqué par » des thèmes et packs de sons, le nom est dessiné dans un cadre isolé au lieu d’être écrit dans une phrase de rcord, et l’identifiant du plugin s’affiche à côté sur l’alerte de quarantaine, la notification, la liste, les fenêtres de consentement et de permissions et le bandeau du mode sans échec ; restent en texte brut les attributs lus par un lecteur d’écran ou en infobulle (`aria-label`, `title`, texte alternatif), l’indication « Remplacé par le pack « … » » des réglages de sons et la légende « Modifier « … » » du créateur de packs ; un plugin dont le nom est celui d’un autre plugin installé, ou s’y confond à l’écran (casse, largeur, accents, espaces et blancs, caractères sans encre, y compris les points de code invisibles non attribués et les séparateurs de ligne, lettres d’autres écritures ramenées aux lettres latines et chiffres qu’elles imitent d’après la table `confusables.txt` d’Unicode 18.0.0, I, 1 et l, 0 et o, rn et m, vv et w), ouvre sa fenêtre de consentement sur un avertissement qui donne l’identifiant de l’autre ; dans la fenêtre de consentement et dans celle des permissions, nom et auteur chacun dans un cadre isolé à part, et description sous l’intitulé « Description fournie par le plugin », pour qu’aucun de ces textes ne passe pour une phrase de rcord ; une mise à jour qui ajoute une permission suspend le plugin jusqu’à un nouvel accord. Mode sans échec : aucun plugin ne démarre.
- Limite assumée : un plugin accordé `theme:css` passe par l’assainisseur et la clôture des zones protégées comme un thème ; il peut gêner la lecture hors des zones, comme un thème. Un plugin voit ce que ses permissions d’événements décrivent (état vocal, statut, activités, thème), jamais un message, un son ou une clé.
- Limite assumée : le Worker partage le processus de rendu de l’onglet ; une page de Chrome qui manque de mémoire peut tomber avec lui, une fois : le plugin ne repart pas au rechargement. Le chien de garde ne borne pas la mémoire d’un plugin. Si vous fermez l’onglet tombé au lieu de le recharger, ou si vous relancez l’application de bureau, rcord ne sait plus qu’il est tombé et le plugin repart : le mode sans échec (Ctrl+Maj+F12 ou l’adresse `?safemode=1`) permet alors de le désactiver. Une chute sans rapport avec les plugins arrête aussi ceux qui tournaient. Sur un téléphone Android, dans Firefox et dans Safari, une chute survenue pendant que l’onglet était caché n’est pas retenue, car ces navigateurs arrêtent d’eux-mêmes les pages cachées sans le dire.

## Traitements audio et vidéo locaux (J60)

- CSP : `script-src` gagne `'wasm-unsafe-eval'` dans la politique du client web (`UI_CONTENT_POLICY` de `crates/rcord-server/src/app.rs`), dans celle de `rcord.exe` (`tauri.conf.json`) et dans le `Caddyfile`, et rien d’autre : ni `'unsafe-eval'`, ni `'unsafe-inline'`, ni origine nouvelle. Ce mot-clé autorise seulement la compilation de WebAssembly ; `eval` et `new Function` restent refusés. Il sert au filtre RNNoise (`rcord-denoise.wasm`, empreinte vérifiée par la CI) et au moteur MediaPipe de détection de la personne. La politique des réponses de l’API (`CONTENT_POLICY` de `middleware/security_headers.rs`), qui ne sert aucun script, n’est pas élargie. Tests : `the_interface_loads_no_third_party_resource_and_caddy_serves_the_same_policy` (serveur, `Caddyfile` compris) et `csp_tests.rs` (bureau).
- Modèles servis par l’instance (`'self'`), jamais par un CDN : `rcord-denoise.wasm`, `vision_wasm_internal.wasm` et `.js` de `@mediapipe/tasks-vision` 0.10.21 (version figée : les versions récentes embarquent une télémétrie vers un domaine de Google) et `selfie_segmenter_landscape.tflite` (Apache 2.0, licence jointe). Aucune image ni aucun son ne quitte l’appareil pour ces traitements ; l’image d’arrière-plan personnelle reste dans IndexedDB.
- Atténuation Windows : commandes Tauri acceptées de la seule fenêtre principale ; chaque ressource Windows (appartement COM, instantané des processus, `PROPVARIANT`, chaîne allouée par COM) est libérée par une enveloppe RAII ou aussitôt lue, et aucune poignée brute ne survit à son enveloppe (leçon de SEC-066) ; journal des volumes d’origine borné à la lecture (512 sessions, clés de 1 024 octets au plus, volumes ramenés entre 0 et 1, fichier illisible ignoré) et écrit par fichier temporaire puis renommage.

## Limites connues

- Si la réponse d’un rafraîchissement se perd (coupure réseau au mauvais moment), le client présente de nouveau l’ancien jeton : le serveur y voit un vol, ferme la session et envoie une alerte. L’utilisateur se reconnecte ; c’est le prix d’une détection sans délai de grâce.
- Les jetons d’accès imprimés par `rcord-cli login` ou utilisés par `rcord-client-core` durent 1 heure et ne sont pas rafraîchis par ces outils ; les robots utilisent leurs jetons d’application, non concernés.
- Le verrouillage par compte peut être déclenché par un tiers qui connaît un nom d’utilisateur ; il ne touche pas les appareils déjà connus du titulaire et dure 15 minutes au plus.
- Le journal de sécurité garde l’adresse IP complète pendant 90 jours (les sessions, elles, ne gardent qu’une adresse approximative).

## Signaler une vulnérabilité

- Signalez-la en privé par l’onglet **Security → Report a vulnerability** du dépôt GitHub (avis de sécurité privé), jamais par une issue publique.
- Décrivez la version (commit), la configuration utile, les étapes de reproduction et l’impact. N’essayez pas une preuve de concept sur une instance qui n’est pas la vôtre.
- Accusé de réception visé sous 72 heures ; correctif ou mesure d’atténuation visé sous 30 jours pour une faille grave, avec un avis publié une fois le correctif disponible et une mention de la personne qui a signalé si elle le souhaite.
