# API REST

Préfixe `/api/v1`. JSON. Authentification : `Authorization: Bearer <token>` (session opaque en base, révocable).

| Méthode | Chemin | Auth | Règle d’accès |
| --- | --- | --- | --- |
| POST | `/auth/register` | non | |
| POST | `/auth/login` | non | |
| POST | `/auth/logout` | oui | |
| GET/DELETE | `/auth/sessions` | oui | sessions de l’appelant ; `DELETE` révoque toutes les autres |
| DELETE | `/auth/sessions/{session_id}` | oui | session de l’appelant |
| POST | `/auth/totp/setup`, `/auth/totp/enable`, `/auth/totp/disable`, `/auth/totp/backup-codes` | oui | mot de passe (`setup`, `disable`, `backup-codes`), code (`enable`, `disable`, `backup-codes`) |
| GET/PATCH | `/users/me` | oui | |
| GET | `/users/{id}`, `/users/{id}/profile` (J26) | oui | soi, ami ou membre d’un serveur commun (profil d’auteur réduit sinon, voir « Profils ») |
| PUT | `/users/@me/status` | oui | J26 : statut, statut personnalisé et activités de la session de l’appelant |
| GET/PATCH | `/users/@me/profile` | oui | J36 : profil complet de l’appelant (pronoms, thème, décoration, jeux préférés) |
| GET | `/users/@me/connections` | oui | J46b : connexions vérifiées de l’appelant (voir « Connexions vérifiées ») |
| GET | `/connections/providers` | oui | J46b : fournisseurs disponibles sur l’instance |
| POST | `/users/@me/connections/{provider}/authorize` | oui | J46b, refait en J57 : adresse du fournisseur et cookie de liaison (web) ou flux à code (bureau) |
| POST | `/users/@me/connections/complete` | oui | J57 : achève un flux de bureau avec le code affiché par la page de retour |
| POST | `/users/@me/connections/domain/challenge`, `/users/@me/connections/domain/verify` | oui | J46b : jeton puis vérification d’un domaine |
| POST | `/users/@me/connections/{id}/refresh` | oui | J46b : connexion de l’appelant |
| PATCH/DELETE | `/users/@me/connections/{id}` | oui | J46b : connexion de l’appelant ; `DELETE` révoque d’abord chez le fournisseur depuis J57 |
| GET | `/api/v1/connections/{provider}/callback` | non | J46b : page HTML de retour (`state` signé et cookie de liaison) ; la page de départ `/start` a disparu en J57 |
| GET | `/api/connections/bluesky/client-metadata.json` | non | J57 : document de métadonnées du client OAuth Bluesky (404 si Bluesky est désactivé) |
| PUT | `/users/@me/relationships/{user_id}/nickname` | oui | J36 : surnom privé d’un ami de l’appelant |
| GET/POST | `/friends` | oui | |
| PUT/DELETE | `/friends/{user_id}` | oui | |
| PUT | `/friends/{user_id}/block` | oui | |
| GET/POST | `/dms` | oui | ami ou guilde commune (1 à 1), amis (groupe) |
| GET | `/dms/search` | oui | messages des seules conversations de l’appelant (J13) |
| GET | `/dms/{id}` | oui | destinataire |
| GET/POST | `/dms/{id}/messages` | oui | destinataire |
| PUT | `/dms/{id}/messages/{message_id}/poll/votes` | oui | destinataire, pas de blocage en 1 à 1 (J13) |
| PUT | `/channels/{id}/messages/{message_id}/poll/votes` | oui | `VIEW_CHANNEL`, pas d’exclusion temporaire (J13) |
| GET/POST | `/users/@me/bookmarks` | oui | signets de l’appelant ; création : accès au message (J13) |
| DELETE | `/users/@me/bookmarks/{bookmark_id}` | oui | signet de l’appelant (J13) |
| PATCH/DELETE | `/dms/{id}/messages/{id}` | oui | destinataire, auteur du message |
| GET | `/dms/{id}/messages/{id}/attachments` | oui | destinataire |
| PUT/DELETE/GET | `/dms/{id}/messages/{id}/reactions/{emoji}` | oui | destinataire |
| GET | `/dms/{id}/pins` | oui | destinataire |
| PUT/DELETE | `/dms/{id}/pins/{message_id}` | oui | destinataire |
| POST | `/dms/{id}/typing` | oui | destinataire |
| POST | `/dms/{id}/call/ring` | oui | destinataire présent dans l’appel, non bloqué (1 à 1) |
| POST | `/dms/{id}/call/decline` | oui | destinataire |
| POST | `/dms/{id}/ack` | oui | destinataire |
| GET | `/read-states` | oui | |
| GET/POST | `/guilds` | oui | |
| GET | `/guilds/{id}` | oui | membre |
| PATCH | `/guilds/{id}` | oui | `MANAGE_GUILD` |
| DELETE | `/guilds/{id}` | oui | propriétaire |
| PUT | `/guilds/{id}/owner` | oui | propriétaire |
| GET | `/guilds/{id}/members` | oui | membre |
| GET | `/guilds/{id}/counts` | oui | membre (J51e) |
| GET | `/guilds/{id}/members/{user_id}/activities` | oui | membre ; pour un robot, le bot officiel seulement (J51e) |
| DELETE | `/guilds/{id}/members/me` | oui | membre, sauf le propriétaire |
| GET | `/guilds/{id}/channels` | oui | membre |
| POST | `/guilds/{id}/channels` | oui | `MANAGE_CHANNELS` |
| PATCH | `/guilds/{id}/channels` | oui | `MANAGE_CHANNELS` |
| PATCH/DELETE | `/channels/{id}` | oui | `MANAGE_CHANNELS` |
| GET | `/guilds/{id}/roles` | oui | membre |
| POST | `/guilds/{id}/roles` | oui | `MANAGE_GUILD`, hiérarchie |
| PATCH/DELETE | `/guilds/{id}/roles/{role_id}` | oui | `MANAGE_GUILD`, hiérarchie |
| GET | `/guilds/{id}/member-roles` | oui | membre |
| PUT/DELETE | `/guilds/{id}/members/{user_id}/roles/{role_id}` | oui | `MANAGE_GUILD`, hiérarchie |
| GET | `/guilds/{id}/search` | oui | membre, salons visibles |
| GET | `/channels/{id}/messages` | oui | `VIEW_CHANNEL` dans le salon |
| POST | `/channels/{id}/messages` | oui | `SEND_MESSAGES` dans le salon |
| PATCH | `/channels/{id}/messages/{id}` | oui | auteur |
| DELETE | `/channels/{id}/messages/{id}` | oui | auteur ou `MANAGE_MESSAGES` dans le salon |
| PUT | `/channels/{id}/messages/{id}/reactions/{emoji}` | oui | `ADD_REACTIONS` dans le salon |
| DELETE | `/channels/{id}/messages/{id}/reactions/{emoji}` | oui | `VIEW_CHANNEL` dans le salon |
| GET | `/channels/{id}/messages/{id}/reactions/{emoji}` | oui | `VIEW_CHANNEL` dans le salon |
| POST | `/channels/{id}/typing` | oui | `SEND_MESSAGES` dans le salon |
| POST | `/channels/{id}/ack` | oui | `VIEW_CHANNEL` dans le salon |
| POST | `/guilds/{id}/ack` | oui | membre ; salons visibles seulement (J19) |
| GET | `/channels/{id}/pins` | oui | `VIEW_CHANNEL` dans le salon |
| PUT/DELETE | `/channels/{id}/pins/{message_id}` | oui | `MANAGE_MESSAGES` dans le salon |
| GET | `/channels/{id}/permissions` | oui | membre |
| GET | `/channels/{id}/overwrites` | oui | membre |
| GET | `/guilds/{id}/overwrites` | oui | membre |
| PUT/DELETE | `/channels/{id}/overwrites/{target_id}` | oui | `MANAGE_ROLES` dans le salon (J50a ; `MANAGE_CHANNELS` avant) |
| POST | `/channels/{id}/sync-permissions` | oui | `MANAGE_ROLES` dans le salon (J50a ; `MANAGE_CHANNELS` en J19) |
| GET | `/channels/{id}/messages/{id}/attachments` | oui | `VIEW_CHANNEL` dans le salon |
| GET | `/embeds/thumb/{nom}?sig=…` | signature | miniature d’un aperçu de lien (J18) ; 404 sans signature valide |
| GET | `/guilds/{id}/invites` | oui | membre : ses invitations ; `MANAGE_GUILD` : toutes |
| POST | `/guilds/{id}/invites` | oui | membre |
| DELETE | `/guilds/{id}/invites/{code}` | oui | auteur de l’invitation ou `MANAGE_GUILD` |
| GET | `/invites/{code}` | non | aperçu public (J17), limité par adresse |
| POST | `/invites/{code}` | oui | |
| POST | `/uploads` | oui | `ATTACH_FILES` dans le salon visé, ou destinataire du message privé visé |
| DELETE | `/uploads/{attachment_id}` | oui | auteur de l’envoi, tant qu’il n’est rattaché à aucun message |
| GET | `/attachments/{id}/download` | non, URL signée | signature `exp` + `sig` délivrée par le serveur |
| GET | `/attachments/{id}` | oui | `VIEW_CHANNEL` dans le salon du message, destinataire du message privé, ou auteur d’un envoi en attente |
| POST | `/voice/join` | oui | `CONNECT` dans le salon ; pour un appel privé, destinataire du message privé non bloqué (1 à 1) |
| POST | `/voice/leave` | oui | |
| POST | `/voice/sfu` | oui | être dans un salon vocal en mode `sfu` |
| GET | `/voice/sfu/stats` | oui | être connecté au SFU d’un salon vocal (J61a) ; ne renvoie que l’état de l’appelant |
| POST | `/voice/token` | oui | être dans un salon vocal en mode `sfu` (sonde UDP, J11) |
| POST | `/voice/soundboard` | oui | être dans un salon vocal ou un appel, ni muet ni en sourdine |
| POST | `/voice/stream-request` | oui | être dans le salon vocal de la cible, qui peut streamer (J43) |
| GET | `/guilds/{id}/sounds` | oui | membre |
| POST | `/guilds/{id}/sounds` | oui | `MANAGE_GUILD` |
| DELETE | `/guilds/{id}/sounds/{sound_id}` | oui | auteur du son ou `MANAGE_GUILD` |
| GET | `/guilds/{id}/sounds/{sound_id}/audio` | oui | membre |
| GET | `/guilds/{id}/emojis` | oui | membre |
| POST | `/guilds/{id}/emojis` | oui | `MANAGE_GUILD`, hors exclusion temporaire |
| DELETE | `/guilds/{id}/emojis/{emoji_id}` | oui | auteur de l’emoji ou `MANAGE_GUILD` |
| GET | `/emojis/{id}.png`, `/emojis/{id}.gif` | non | public, cache d’un an |
| POST/DELETE | `/guilds/{id}/icon`, `/guilds/{id}/banner` | oui | `MANAGE_GUILD` |
| GET | `/guilds/{id}/member-profiles` | oui | membre |
| GET/PATCH | `/guilds/{id}/members/@me` | oui | membre |
| POST/DELETE | `/guilds/{id}/members/@me/avatar` | oui | membre |
| POST/DELETE | `/users/@me/banner` | oui | soi |
| PATCH | `/voice/state` | oui | être dans un salon vocal ; `STREAM` dans ce salon pour activer l’écran ou la caméra ; cibles de chuchotement présentes dans ce salon (J24) |
| POST | `/voice/agreements` | oui | tenir, sur cet appareil, une place dans un salon vocal (J61b) |
| GET (WebSocket) | `/voice/relay` | jeton dans le premier message | être dans un salon vocal ; repli média décrit dans `voice.md` |
| PATCH | `/guilds/{id}/voice-states/{user_id}` | oui | `MUTE_MEMBERS`, `DEAFEN_MEMBERS` ou `MOVE_MEMBERS` selon l’action, et un rôle plus haut que la cible |
| DELETE | `/guilds/{id}/members/{user_id}` | oui | `KICK_MEMBERS`, hiérarchie |
| PATCH | `/guilds/{id}/members/{user_id}` | oui | `MODERATE_MEMBERS`, hiérarchie |
| PATCH | `/guilds/{id}/members/{user_id}/nick` | oui | `MANAGE_NICKNAMES`, hiérarchie (J43) |
| GET | `/guilds/{id}/timeouts` | oui | membre |
| GET | `/guilds/{id}/bans` | oui | `BAN_MEMBERS` |
| PUT/DELETE | `/guilds/{id}/bans/{user_id}` | oui | `BAN_MEMBERS`, hiérarchie pour un membre |
| GET | `/guilds/{id}/audit-logs` | oui | `VIEW_AUDIT_LOG` |
| POST | `/guilds/{id}/reports` | oui | membre |
| GET | `/guilds/{id}/reports` | oui | modérateur : `MANAGE_MESSAGES`, `KICK_MEMBERS`, `BAN_MEMBERS` ou `MODERATE_MEMBERS` |
| PATCH | `/guilds/{id}/reports/{report_id}` | oui | modérateur |
| POST | `/channels/{id}/messages/bulk-delete` | oui | `MANAGE_MESSAGES` dans le salon |
| POST | `/invites/{code}/accept` | oui | comme `POST /invites/{code}` |
| POST | `/auth/password` | oui | |
| GET/PATCH/DELETE | `/users/@me` | oui | `GET` et `PATCH` équivalent à `/users/me` ; `DELETE` avec le mot de passe |
| GET | `/users/@me/account` | oui | |
| GET | `/users/@me/export` | oui | |
| GET/PATCH | `/users/@me/settings` | oui | réglages de l’appelant ; un réglage de serveur exige d’en être membre, un réglage de salon `VIEW_CHANNEL` |
| POST/DELETE | `/users/@me/avatar` | oui | |
| GET | `/avatars/{name}` | non | |
| GET | `/instance` | non | |
| GET | `/instance/privacy` | non | |
| GET | `/admin/overview` | oui | administrateur de l’instance |
| GET/PATCH | `/admin/settings` | oui | administrateur de l’instance |
| PUT | `/admin/privacy` | oui | administrateur de l’instance |
| GET/POST | `/admin/invites` | oui | administrateur de l’instance |
| DELETE | `/admin/invites/{code}` | oui | administrateur de l’instance |
| GET | `/admin/users` | oui | administrateur de l’instance |
| PATCH | `/admin/users/{user_id}` | oui | administrateur de l’instance |
| POST | `/admin/users/{user_id}/revoke-sessions`, `/admin/users/{user_id}/password` | oui | administrateur de l’instance |
| GET | `/admin/guilds` | oui | administrateur de l’instance |
| DELETE | `/admin/guilds/{guild_id}` | oui | administrateur de l’instance |
| GET | `/admin/reports` | oui | administrateur de l’instance |
| POST | `/admin/backup`, `/admin/purge` | oui | administrateur de l’instance |
| GET | `/metrics` | jeton | `Authorization: Bearer` avec `RCORD_METRICS_TOKEN` ou le jeton de session d’un administrateur de l’instance, boucle locale comprise depuis J15 |
| GET | `/health` | non | |
| GET | `/plugin-sandbox` | non | document fixe du bac à sable des plugins JavaScript (J59-HS-b) : mêmes octets pour tous, aucune donnée de compte ; CSP `default-src 'none'` … `frame-ancestors 'self'; sandbox allow-scripts`, `X-Frame-Options: SAMEORIGIN`, `Permissions-Policy` qui refuse tout, `Cache-Control: no-cache` ; `POST` répond 405 (test e2e) ; soumise, comme les autres routes hors `/health`, au seau à jetons par adresse IP et à la règle HTTPS hors boucle locale |

Mots de passe : Argon2id. Jetons de session : 32 octets aléatoires en hexadécimal, rendus une seule fois au client ; la base n’en garde que l’empreinte SHA-256 (`sessions.token_hash`, depuis la migration `0012`).

## Identifiants

Les identifiants sont des snowflakes de 64 bits (`rcord-proto::ids`). Dans tout le JSON du protocole, REST comme gateway, ils sont écrits en **chaînes décimales** : `"id": "114677123456789012"`. Ils dépassent 2^53 et ne tiennent donc pas dans un `Number` JavaScript ; un client les garde tels quels, en chaînes.

- Le serveur émet toujours des chaînes : champs `id`, `guild_id`, `channel_id`, `user_id`, `owner_id`, `author_id`, `message_id`, `role_id`, `parent_id`, `reply_to`, `inviter_id`, `target_id`, `dm_id`, `last_read_message_id`, `last_message_id`, et listes `role_ids`, `recipient_ids`, `participants`, `mention_roles`, `attachment_ids`.
- En entrée, un identifiant est accepté en chaîne décimale (1 à 20 chiffres, sans signe ni espace) ou en entier JSON non signé. Toute autre valeur rend le corps illisible pour la route : 422.
- Dans une URL ou un paramètre de requête (`before`, `after`, `around`, `channel_id`), l’identifiant s’écrit en chiffres.
- Restent des nombres : les masques de permissions (`permissions`, `allow`, `deny`), `position`, `color`, les compteurs, `ssrc`, et les dates des invitations (secondes Unix).

## Codes de réponse

| Code HTTP | Cas |
| --- | --- |
| 400 | entrée invalide |
| 422 | corps JSON bien formé mais illisible pour la route : champ obligatoire absent, type inattendu, identifiant mal écrit |
| 401 | session absente, révoquée ou expirée ; compte désactivé ou supprimé (pour un jeton) ; identifiants de connexion incorrects ; second facteur manquant (`code` 40011, `message` `mfa_required`) ou faux (`code` 40012, `message` `mfa_invalid`) |
| 403 | requête en HTTP clair venue d’une autre machine (`code` 40030, J15, voir « Transport ») ; ouverture d’un WebSocket depuis une origine étrangère (J15) ; membre de la guilde sans la permission requise ou de rang insuffisant ; relation bloquée ; message privé vers un inconnu ; URL de fichier mal signée ou expirée ; membre exclu temporairement ; utilisateur banni qui suit une invitation ; inscription fermée ou code d’invitation d’instance invalide ; connexion à un compte désactivé ; mot de passe actuel incorrect ; code TOTP ou de secours faux hors de la connexion ; route d’administration sans être administrateur |
| 404 | ressource inconnue, ou guilde dont l’appelant n’est pas membre |
| 413 | fichier ou corps de requête trop volumineux ; quota de stockage du compte ou de l’instance atteint (`code` 40063, J34) |
| 429 | limite de débit atteinte ; depuis J15 aussi : échecs du second facteur d’un compte, plafond horaire des inscriptions ouvertes ; depuis J34 : compte ou appareil verrouillé après 5 échecs de mot de passe (`code` 40064, `Retry-After`, le bon mot de passe aussi refusé pendant le délai), voir « Durcissement de la sécurité (J34) » |
| 503 | service momentanément indisponible (hachage saturé, SFU injoignable) ; `POST /auth/totp/setup` sur un serveur sans clé de chiffrement des secrets TOTP (J15) |

## Entrées

- `POST /auth/register` : `username` de 2 à 32 caractères (lettres, chiffres, `_`, `-`, `.`), `password` de 8 à 128 caractères, `invite_code` facultatif. Un nom déjà pris répond 400. Un nom qu’on prendrait à l’œil pour celui d’un autre compte répond 400 `40167`, sans dire lequel ; un nom qui mélange plusieurs alphabets répond 400 `40168` (voir « Noms qui se ressemblent »). Le mode d’inscription de l’instance (`GET /instance`) décide : `open` accepte tout le monde ; `invite_only` exige un `invite_code` d’instance valide (ni expiré, ni épuisé), consommé dans la même transaction que la création du compte (403 sinon) ; `closed` répond 403. Depuis J15, en mode `open`, 30 comptes au plus sont créés par heure sur toute l’instance (comptés en base d’après `users.created_at`, donc après un redémarrage aussi) : au-delà, 429 ; une inscription par code d’invitation y échappe. La limite par adresse (tableau des seaux) s’applique en plus, quel que soit le mode.
- `POST /auth/login` : `{ "username", "password", "totp_code"? }`. Un mot de passe faux répond toujours 401 (`code` 40001). Mot de passe juste et double authentification active : sans `totp_code` (ou vide), 401 `{ "code": 40011, "message": "mfa_required" }` ; code faux, déjà utilisé ou hors fenêtre, 401 `{ "code": 40012, "message": "mfa_invalid" }`. `totp_code` vaut soit 6 chiffres (TOTP), soit un code de secours (16 caractères, tirets, espaces et casse ignorés), qui est alors consommé. Ensuite seulement, 403 pour un compte désactivé par l’administrateur. La session créée retient le `User-Agent` (256 caractères au plus, sans caractère de contrôle) et l’adresse approximative du client (voir « Sessions »). Depuis J15, la requête accepte aussi `device_token` (64 caractères hexadécimaux) et la réponse porte `device_token` : voir « Jeton d’appareil (J15) » ci-dessous.
- `POST /auth/register` crée aussi une session, avec les mêmes informations, et un premier jeton d’appareil (`device_token`).

### Jeton d’appareil (J15, F-AUTH-03)

- Chaque connexion réussie (mot de passe et second facteur compris) et chaque inscription renvoient `device_token`, 32 octets aléatoires en hexadécimal. Le serveur n’en garde que l’empreinte SHA-256 (table `login_devices`, migration `0018`), 20 par compte au plus (les moins récemment utilisés sont oubliés), effacés après 180 jours sans usage, à la suppression du compte et à la réinitialisation du mot de passe par l’administrateur. Un changement de mot de passe par l’utilisateur les garde.
- Le client le mémorise par serveur et par nom d’utilisateur et le renvoie dans `POST /auth/login` (`device_token`). Le jeton n’ouvre aucune session à lui seul : il ne fait que choisir le compteur d’échecs.
- Sans jeton valide pour ce compte (absent, mal formé, inconnu, expiré ou d’un autre compte), les échecs de mot de passe comptent sur le compteur du compte pour les appareils inconnus : 10 échecs par fenêtre de 5 minutes. Avec un jeton valide du compte, ils comptent sur le compteur de cet appareil seul (10 par 5 minutes).
- Depuis la finalisation de J15, ces deux compteurs ne bloquent que les tentatives fausses : le mot de passe est toujours vérifié ; s’il est bon, la connexion continue (second facteur compris), même depuis un appareil inconnu et compteur plein ; s’il est faux et que le compteur est plein, la réponse est 429 au lieu de 401. Personne ne peut donc bloquer le titulaire en tapant de faux mots de passe. En contrepartie, ces compteurs ne bornent plus le nombre d’essais : seul le seau par adresse de `POST /auth/login` (30, puis 1 toutes les 10 secondes ; une adresse IPv6 publique compte pour tout son /64) et les deux places de hachage Argon2 (503 après 10 secondes d’attente) le font. Le jeton d’appareil reste dans le protocole, mais il ne sert plus qu’à séparer les compteurs.
- Seuls les échecs comptent ; une connexion réussie ne remet pas le compteur à zéro. Une réponse `mfa_required` (code absent) n’est pas un échec.
- Second facteur : avec le bon mot de passe, un code TOTP ou de secours faux compte sur un compteur du compte (10 échecs par 15 minutes, puis 429), commun à la connexion, à `POST /auth/totp/disable` et à `POST /auth/totp/backup-codes`. Ce compteur-là garde son plafond (choix validé) : compteur plein, même un bon code reçoit 429 jusqu’à la fin de la fenêtre. Seul qui connaît le mot de passe peut l’entamer ; le titulaire qui le voit se remplir doit changer de mot de passe.
- Ces trois compteurs sont en base (table `auth_throttle`, fenêtres en secondes Unix) et survivent à un redémarrage ; les lignes expirées sont purgées par la purge périodique.
- Noms de guilde et de salon : 1 à 64 caractères après suppression des espaces de début et de fin.
- Messages : `content` de 1 à 4000 caractères après la même suppression, ou vide s’il y a au moins une pièce jointe ; `reply_to` facultatif, message non supprimé du même salon ; `attachment_ids` facultatif, 10 au plus. Voir « Messages ».
- `POST /guilds/{id}/invites` : corps facultatif `{ "max_uses": 1..10000, "ttl_secs": 1..2592000 }`. Le code renvoyé fait 16 caractères hexadécimaux. `POST /invites/{code}` (ou `POST /invites/{code}/accept`, même route) répond 404 pour un code inconnu, expiré ou épuisé, et 403 à un utilisateur banni de la guilde. Depuis J17, un appelant déjà membre de la guilde reçoit 200 quel que soit l’état de l’invitation (voir « Invitations »), et un code mal formé (autre chose que 1 à 64 lettres, chiffres, `-` ou `_`) répond 404 sans requête en base.
- `POST /guilds` : 400 quand l’appelant possède déjà `max_guilds_per_user` serveurs (réglage de l’instance, sans limite par défaut).
- `POST /uploads` : voir « Pièces jointes ».
- `POST /voice/join` : `{ "guild_id", "channel_id" }`, salon vocal de la guilde, ou depuis J10 `{ "dm_id" }` pour un appel privé (400 si le corps nomme les deux cibles ou aucune ; 404 pour un non-destinataire ; 403 dans un message privé 1 à 1 dont l’un des deux membres a bloqué l’autre). Pour un appel privé, la réponse porte `guild_id: null` et `dm_id`, `channel_id` valant l’identifiant du message privé ; voir `voice.md`, « Appels privés ». La réponse contient `guild_id`, `channel_id`, `mode` (`sfu` ou `p2p`, fixé pour tout le salon), `ssrc`, `participants` (membres déjà dans le salon et joignables par le gateway), `ice_servers` (`RCORD_STUN_SERVERS`), `endpoint` et `token` (jeton vocal à présenter au SFU ; tous deux `null` quand `RCORD_VOICE_TOKEN_SECRET` est vide). L’appel inscrit l’utilisateur dans le salon avec les drapeaux `server_mute` et `server_deaf` enregistrés sur le membre et diffuse `VOICE_STATE_UPDATE`. Depuis J19, un salon dont `user_limit` n’est pas nul refuse l’entrée quand il compte déjà ce nombre de participants : 403 avec `{ "code": 40032, "message": "voice channel is full" }`. Passent quand même : un membre déjà présent dans le salon (reconnexion), et les membres qui ont `MOVE_MEMBERS` dans le salon (donc aussi le propriétaire et `ADMINISTRATOR`). Le contrôle et l’inscription se font sous le même verrou : deux entrées simultanées ne dépassent pas la limite. Abaisser la limite ne fait sortir personne, et un modérateur peut toujours déplacer un membre vers un salon plein. Les droits (session, salon, `CONNECT`, exclusion temporaire, destinataire et blocage d’un appel privé) sont lus avant que la place n’existe : un refus (401, 403 ou 404) laisse l’appelant où il était, et personne n’est prévenu. Quand la base ne permet pas de les lire, la réponse est 503, code `50005`, avec `Retry-After: 2` : ce n’est pas un refus, la même demande peut être refaite. Le même code vaut pour `PATCH /voice/state`, `POST /voice/sfu`, le déplacement d’un membre et la prise de parole en conférence. Une entrée refusée compte dans la limite de débit de cette route. `returning: true` (J61b, facultatif, `false` par défaut) dit que le client revient de lui-même : 409, code `40159`, sauf si l’appareil tient encore la place, si elle a pris fin par une coupure, ou si le serveur a démarré depuis moins de 5 minutes sans avoir encore eu cette personne en vocal ; la réponse peut nommer un autre salon si un modérateur a déplacé la personne (`voice.md`, « Revenir n’est pas entrer »). `encrypts_media: true` (J62b, facultatif, `false` par défaut) déclare que l’appareil sait chiffrer son et image ; `encrypted: true` dans la réponse dit que l’appel l’est (voir « Appels chiffrés », plus bas). Parcours complet : `voice.md`.
- `POST /voice/sfu` : `{ "token" | "session", "sdp", "subscriptions": [{ "mid", "user_id", "source"?, "quality"? }], "publications"?: [{ "mid", "source" }] }`. Un abonnement sans `source` reçoit l’audio du membre ; avec `source` (`screen` ou `camera`) il reçoit sa vidéo, `quality` valant `auto` (défaut), `720p30`, `1080p30`, `720p60`, `1080p60` ou `1440p60` ; avec `"source": "screen", "track": "audio"` il reçoit le son de l’écran (J11). `publications` (trois au plus, avec `sdp` seulement) déclare les transceivers émis par l’appelant : `{ "mid", "source", "profile"?, "track"? }`, `profile` étant le profil d’émission et `track: "audio"` le son de l’écran ; 400 au-delà, pour un `mid` illisible, une piste audio d’une autre source que l’écran ou un couple source et piste cité deux fois. Avec `sdp`, offre WebRTC transmise au SFU ; réponse `{ session, sdp }`. Sans `sdp` (`session` obligatoire), simple mise à jour des abonnements ; réponse `{ session, sdp: null }`. Depuis J61a, `quality` accepte aussi `1440p30`, `2160p30`, `2160p60`, `high`, `medium` et `data_saver` ; l’offre peut porter `codecs: { send, receive }` (codecs `av1`, `vp9`, `h265`, `h264`, `vp8`, sans doublon, 8 au plus, seulement avec `sdp`, sinon 400), fixés pour toute la session ; la réponse ajoute `limits: { layer_kbps, egress_kbps }` (champ absent sans plafond ; `egress_kbps` est expérimental et déconseillé, voir `voice.md`) et `codecs` (les `VOICE_CODEC_UPDATE` de l’appelant). 400 si l’appelant n’est dans aucun salon vocal, s’il y est entré depuis une autre session de connexion, si le salon est en mode `p2p` ou si le SFU refuse (motif dans le message) ; 403 pour un jeton faux, expiré ou émis pour un autre utilisateur ou un autre salon ; 503 quand le SFU est injoignable, le salon basculant alors en `p2p` (`VOICE_MODE_UPDATE`). Détails et limites : `voice.md`.
- `PATCH /guilds/{id}/voice-states/{user_id}` : `{ "server_mute"?, "server_deaf"?, "channel_id"?, "disconnect"? }`, au moins un champ (400 sinon). Voir « Modération vocale ».
- `POST /voice/leave` retire l’utilisateur de son salon vocal ; sans effet s’il n’y est pas.
- `POST /voice/token` (J11) : `{ channel_id, token, ssrc }`, un jeton vocal neuf pour le salon de l’appelant, à usage unique, présenté ensuite à `POST /voice/sfu` par la sonde UDP d’un client relayé (`voice.md`, « Sonde UDP »). 400 hors d’un salon vocal, pour un salon rejoint depuis une autre session de connexion ou dans un salon en `p2p` ; 403 pour un appel privé bloqué ; 503 sans `RCORD_VOICE_TOKEN_SECRET` ; 6 par minute.
- `POST /voice/soundboard` (J11) : `{ "sound_id" }` (son de la guilde du salon vocal) ou `{ "builtin" }` (`airhorn`, `applause`, `drumroll`, `chime`, `tada`, `sad-trombone`), l’un ou l’autre (400 sinon). 400 hors d’un salon vocal ou pour un `sound_id` dans un appel privé ; 403 si l’appelant est muet ou en sourdine (lui-même ou par un modérateur) ; 404 pour un son inconnu de la guilde. Réponse et diffusion à l’audience vocale : `VOICE_SOUNDBOARD`. 8 par 20 secondes.
- `PATCH /voice/state` : `{ "self_stream"?: bool, "self_video"?: bool }`, au moins un champ (400 sinon), active ou coupe le partage d’écran et la caméra. 400 si l’appelant n’est dans aucun salon vocal ou si un autre de ses appareils tient la place ; 403 s’il active l’un des deux sans `STREAM` (avec `VIEW_CHANNEL` et `CONNECT`) dans ce salon ; couper est toujours permis. Dans un appel privé, tout destinataire a d’office le droit de diffuser, mais un membre d’un message privé 1 à 1 bloqué reçoit 403 (le contrôle vaut aussi pour `POST /voice/sfu`). Réponse : l’état vocal complet (forme de `VOICE_STATE_UPDATE`), diffusé à la guilde quand il change, et transmis au SFU qui ne relaie la vidéo d’une source qu’autorisée. `POST /voice/join` remettant ces deux drapeaux à `false`, un client qui diffusait les redemande par cette route après chaque entrée dans un salon. 30 changements par minute. Voir `voice.md`, section « Vidéo ».
- Chuchotement ciblé (J24) : `PATCH /voice/state` accepte aussi `{ "whisper_targets": ["<user_id>", …] }`, seul ou avec les drapeaux vidéo. Liste vide : retour à la parole vers tout le salon. 400 si l’appelant n’est dans aucun salon vocal, s’il se nomme lui-même, au-delà de 10 cibles (après dédoublonnage) ou si une cible n’est pas dans son salon. La réponse (forme de `VOICE_STATE_UPDATE`, inchangée) n’arrive qu’une fois la route du SFU resserrée ; 503 si le SFU ne confirme pas (la liste précédente est alors rétablie et rien n’est annoncé) ; l’émetteur et les cibles reçoivent `VOICE_WHISPER_UPDATE`, les autres participants rien. Seau à part de 120 changements par minute (`voice-whisper`), pour le mode « maintien » de l’interface. Voir `voice.md`, « Chuchotement ciblé (J24) ».
- `POST /guilds`, `POST /invites/{code}` et `POST /guilds/{id}/channels` émettent aussi `GUILD_CREATE` (pour l’appelant) ou `CHANNEL_CREATE` (pour la guilde) sur le gateway. `POST /invites/{code}` émet en plus `GUILD_MEMBER_ADD` vers la guilde quand l’appelant n’en était pas déjà membre.

## Serveurs

Une guilde est `{ id, name, owner_id, icon_url }`. `icon_url` vaut `null` tant qu’aucune icône n’est définie.

- `POST /guilds` avec `{ "name" }` crée dans une seule transaction la guilde, l’appartenance de son propriétaire, son rôle « tout le monde » et deux salons : `general` (texte, position 0) et `General` (vocal, position 1).
- `PATCH /guilds/{id}` avec `{ "name", "icon_url" }` : seuls les champs présents changent, au moins un est requis. Depuis J15, `icon_url` n’accepte que `null` ou une chaîne vide, qui retire l’icône ; toute URL répond 400 (l’icône s’envoie en fichier par `POST /guilds/{id}/icon`, et une image d’un site tiers révélerait l’adresse IP des membres à ce site). Renvoie la guilde et émet `GUILD_UPDATE`.
- `PUT /guilds/{id}/owner` avec `{ "user_id" }` transmet la propriété à un autre membre : 400 pour soi-même, 404 si la cible n’est pas membre, 403 si l’appelant n’est pas le propriétaire. L’ancien propriétaire redevient un membre ordinaire. Renvoie la guilde et émet `GUILD_UPDATE`. Depuis le correctif de J40, un successeur encore en attente du règlement en est libéré dans la même transaction et reçoit `MEMBER_SCREENING_UPDATE` `pending: false`.
- `DELETE /guilds/{id}` supprime la guilde avec ses salons, messages, pièces jointes, rôles, réglages de salon et invitations, les messages et les fichiers par lots juste après la réponse ; l’index de recherche est nettoyé et les fichiers joints sont retirés du disque. Les états vocaux de la guilde sont retirés. Émet `GUILD_DELETE` vers tous les membres.
- `DELETE /guilds/{id}/members/me` fait quitter la guilde à l’appelant : ses rôles et ses réglages de salon personnels sont supprimés, son état vocal dans la guilde aussi ; ses messages restent. Le propriétaire reçoit 400 : il doit d’abord transmettre la propriété ou supprimer la guilde. Émet `GUILD_DELETE` vers l’appelant et `GUILD_MEMBER_REMOVE` vers la guilde.

## Salons

Un salon est `{ id, guild_id, name, kind, parent_id, position, topic, slowmode_secs, user_limit }`, `kind` valant `text`, `voice` ou `category`. Depuis J19 : `topic` est le sujet (texte de 0 à 1 024 caractères, salons textuels seulement), `slowmode_secs` le mode lent en secondes (0 à 21 600, salons textuels seulement, 0 = désactivé) et `user_limit` la limite de participants (0 à 99, salons vocaux seulement, 0 = illimité) ; un client plus ancien qui omet ces champs lit des valeurs neutres. `GET /guilds/{id}/channels` les renvoie triés par `position` puis par `id` ; le `topic` d’un salon où l’appelant n’a pas `VIEW_CHANNEL` y est rendu vide, comme dans `READY` et `GUILD_CREATE`.

- `POST /guilds/{id}/channels` avec `{ "name", "kind", "parent_id" }` place le salon après tous les autres (`position` = plus grande position de la guilde + 1). `parent_id`, facultatif, désigne une catégorie de la même guilde ; une catégorie n’a jamais de parent (400).
- `PATCH /channels/{id}` avec `{ "name", "position", "parent_id", "topic", "slowmode_secs", "user_limit" }` : seuls les champs présents changent, au moins un est requis. `position` va de 0 à 10 000. `parent_id: null` sort le salon de sa catégorie. `topic` est débarrassé de ses blancs de début et de fin (`""` l’efface) ; un sujet de plus de 1 024 caractères, un `slowmode_secs` au-delà de 21 600, un `user_limit` au-delà de 99, un sujet ou un mode lent non nuls sur un salon qui n’est pas textuel et une limite non nulle sur un salon qui n’est pas vocal répondent 400. Renvoie le salon et émet `CHANNEL_UPDATE` s’il a changé : d’abord à toute la guilde avec un `topic` vide, puis, quand le salon a un sujet, une seconde fois avec le salon complet aux seuls membres qui ont `VIEW_CHANNEL`. Un changement de `parent_id` émet en plus `CHANNEL_PERMISSIONS_SYNC` (les permissions héritées changent) et retire des salons vocaux les membres qui n’y ont plus accès.
- `PATCH /guilds/{id}/channels` avec `[{ "id", "position", "parent_id" }]` réordonne de 1 à 200 salons en une transaction ; `parent_id` est facultatif (absent : inchangé, `null` : hors catégorie). Un salon cité deux fois ou une position hors bornes répond 400, un salon inconnu de la guilde 404, et rien n’est alors appliqué. Renvoie la liste complète des salons et émet `CHANNEL_UPDATE` pour chaque salon réellement déplacé.
- `DELETE /channels/{id}` supprime le salon avec ses messages, ses pièces jointes et ses réglages ; l’index de recherche est nettoyé. Le salon disparaît aussitôt pour tout le monde ; ses messages et ses fichiers sont ensuite effacés par lots, sans bloquer les envois des autres salons, et un arrêt du serveur ne laisse rien derrière lui : l’effacement reprend au démarrage. Supprimer une catégorie conserve ses salons, qui repassent à `parent_id: null`. Les membres présents dans un salon vocal supprimé en sont retirés (`VOICE_STATE_UPDATE`). Émet `CHANNEL_DELETE`. Limite commune aux salons, aux rôles et aux webhooks : voir « Suppressions en rafale » (`40192`).

Deux salons peuvent porter la même `position` : l’ordre se départage alors par `id`. L’interface réécrit des positions consécutives pour le groupe qu’elle réordonne (salons d’une même catégorie, salons hors catégorie, ou catégories entre elles).

## Messages

Un message est `{ id, channel_id, author_id, content, edited, reply_to, pinned, reactions, attachments, mentions, mention_roles, mention_everyone }`. `attachments` est une liste de pièces jointes (voir plus bas), `mentions` une liste d’utilisateurs, `mention_roles` une liste d’identifiants de rôles. Depuis J18, un message porte aussi `embeds` (aperçus de liens, absent quand il n’y en a aucun) et `embeds_suppressed` (présent et `true` quand l’auteur ou un modérateur a masqué les aperçus) ; voir « Aperçus de liens (J18) ».

- `GET /channels/{id}/messages?limit=&before=&after=&around=` renvoie de 1 à 100 messages (50 par défaut), toujours du plus ancien au plus récent. Sans ancre : les plus récents. `before` : ceux qui précèdent ce message. `after` : ceux qui le suivent. `around` : une fenêtre centrée sur ce message — `(limit - 1) / 2` messages plus anciens, le message, puis les suivants — et 404 si le message n’existe pas dans ce salon ou a été supprimé. Deux ancres à la fois répondent 400.
- `POST /channels/{id}/messages` avec `{ "content", "reply_to", "attachment_ids" }` renvoie le message complet et émet `MESSAGE_CREATE` avec ce même message. Une pièce jointe exige `ATTACH_FILES` ; chaque identifiant doit désigner un envoi de l’auteur encore en attente (400 sinon, et rien n’est créé).
- Mode lent (J19) : dans un salon dont `slowmode_secs` n’est pas nul, un membre ne peut envoyer qu’un message par intervalle. Un envoi trop rapproché répond 429 avec `{ "code": 40031, "message", "retry_after" }` et l’en-tête `Retry-After`, tous deux en secondes entières arrondies au-dessus ; rien n’est créé. Les membres qui ont `MANAGE_CHANNELS` ou `MANAGE_MESSAGES` dans le salon (donc aussi le propriétaire et `ADMINISTRATOR`) n’y sont pas soumis et ne laissent aucune marque. La marque du dernier envoi (table `channel_slowmode`, une ligne par salon et par membre) est posée dans la même transaction que le contrôle : deux envois simultanés ne passent pas tous les deux ; un envoi refusé ensuite pour une autre raison (pièce jointe étrangère) rend la marque précédente. Modifier un message, réagir et voter ne sont pas ralentis. La purge périodique efface les marques de plus de 6 heures. Dans un forum ou un salon Médias, le mode lent compte ensemble les publications (`POST /channels/{id}/forum/posts`) et les réponses dans leurs fils, avec la même marque par membre (réglable depuis « Modifier le salon » depuis l’audit de J58a).
- `PATCH /channels/{id}/messages/{id}` avec `{ "content" }` renvoie le message modifié (contenu canonique, mentions à jour) et émet `MESSAGE_UPDATE`. Le contenu peut devenir vide si le message garde une pièce jointe. Depuis J18, le corps accepte aussi `{ "suppress_embeds": true|false }`, seul ou avec `content` (400 si aucun des deux n’est donné) : `content` reste réservé à l’auteur (403), `suppress_embeds` est ouvert à l’auteur et à qui a `MANAGE_MESSAGES` dans le salon (403 sinon). Masquer les aperçus ne marque pas le message comme modifié ; l’événement n’est émis que si quelque chose a changé.
- `DELETE /channels/{id}/messages/{id}` répond `ok`, émet `MESSAGE_DELETE` et retire du disque les pièces jointes du message.

### Mentions

Le serveur résout les mentions à l’envoi et à la modification, puis enregistre le contenu sous forme canonique :

| Saisie | Forme enregistrée | Résultat |
| --- | --- | --- |
| `@nom_utilisateur` ou `<@id>` | `<@id>` | `mentions` contient l’utilisateur s’il est membre de la guilde (destinataire, dans un message privé) |
| `@nom du rôle` ou `<@&id>` | `<@&id>` | `mention_roles` contient le rôle s’il appartient à la guilde |
| `@everyone`, `@here`, `<@&id_de_la_guilde>` | inchangée | `mention_everyone` vaut `true` si l’auteur a `MENTION_EVERYONE` dans le salon ; toujours accepté en message privé |
| `<#id>` | inchangée | salon cité, affiché par le client |

- Les noms sont comparés sans tenir compte de la casse. Un nom de rôle peut contenir des espaces : le rôle au nom le plus long l’emporte, et un rôle l’emporte sur un utilisateur de même nom. Une ponctuation finale (`.` ou `-`) qui n’appartient pas au nom reste hors de la mention.
- Rien n’est résolu dans du code (entre accents graves ou dans un bloc), après `\@`, ni quand `@` suit une lettre, un chiffre ou `_` (adresse électronique).
- Depuis J58-fix-a, le serveur lit le texte comme le client l’affiche : seul ce qui s’affiche comme une mention notifie. Un jeton échappé (`\<@id>`, `\<@&id>`, `\@everyone`, `\@here`) s’affiche tel quel et ne notifie personne ; `\\<@id>` (barre oblique elle-même échappée) reste une mention. Une mention dans du code (un accent grave non fermé n’ouvre pas de code), dans une adresse (`https://exemple.fr/@everyone`, nue ou entre chevrons) ou dans le texte d’un lien masqué ne compte pas, pas plus qu’un nom, `@everyone` ou `@here` collé à un mot ; un jeton `<@id>` collé à un mot compte, comme une mention dans un spoiler, une citation, du gras, du barré, un titre ou un sous-texte. La table de cas partagée `docs/protocol/mentions-cases.json` (et le corpus `mentions-corpus.json`) est lue par les tests du serveur (`api/mentions.rs`, `api/mention_scan.rs`), de l’interface (`tests/j58fixa.test.ts`) et de Nex (`tests/test_mention_scan.py`) : un changement de règle se fait dans la table, et les trois doivent rester d’accord. L’analyse reste linéaire en la taille du message.
- Un jeton `<@id>` ou `<@&id>` qui ne désigne personne reste dans le contenu sans figurer dans les listes : un client ne l’affiche comme mention que s’il est dans `mentions` ou `mention_roles`.
- 100 utilisateurs et 100 rôles distincts au plus sont résolus par message.
- À l’envoi, `mention_count` augmente de 1 dans l’état de lecture de chaque membre visé qui a `VIEW_CHANNEL` dans le salon : utilisateurs mentionnés, détenteurs des rôles mentionnés, tous les membres pour `@everyone`, les membres connectés au gateway pour `@here`. L’auteur n’est jamais compté. Une modification met à jour les listes sans toucher aux compteurs ; supprimer un message retire 1 aux utilisateurs qu’il mentionnait nommément et qui ne l’avaient pas lu.

## Pièces jointes

Une pièce jointe est `{ id, message_id, filename, content_type, size_bytes, width, height, url, thumb_url }`. `message_id` vaut `null` tant que l’envoi n’est rattaché à aucun message ; `width`, `height` et `thumb_url` ne sont renseignés que pour une image.

- `POST /uploads` : `multipart/form-data` avec un champ texte `channel_id` **ou** `dm_id` (le salon ou le message privé auquel le fichier est destiné, à placer avant le fichier), puis un champ `file` unique de 1 octet au plus petit de `max_file_bytes` (réglage de l’instance, 10 Mio par défaut, 500 Mio au plus, borné par `RCORD_MAX_UPLOAD_MB`) et de 10 Mio (413 au-delà) ; depuis J59a, un fichier plus gros passe par un envoi fragmenté (voir « Envoi fragmenté avec reprise »). Le quota de stockage de l’envoyeur s’applique aussi : son propre `storage_quota_bytes`, à défaut `default_storage_quota_bytes` de l’instance, sans limite si les deux sont nuls ; un envoi qui ferait dépasser l’espace restant répond 413. Depuis J15, `instance_storage_quota_bytes` (réglage d’administration) borne en plus la somme des tailles de toutes les pièces jointes de l’instance, envois en attente compris : un envoi qui la ferait dépasser répond 413, quel que soit l’envoyeur. L’espace utilisé (`storage_used_bytes`) est la somme des tailles enregistrées des pièces jointes envoyées, tenue à jour par des déclencheurs SQL à chaque ajout et suppression. Le fichier est lu en flux et écrit sur disque par morceaux, sans jamais être chargé en entier en mémoire. Renvoie la pièce jointe en attente. 20 envois en attente au plus par utilisateur (400) ; un envoi jamais rattaché est supprimé au bout de `pending_upload_retention_hours` (24 heures par défaut). Un membre exclu temporairement reçoit 403 pour un salon de la guilde.
- Le type est déterminé par le serveur d’après les premiers octets du fichier ; le type annoncé par le client n’est jamais repris tel quel (il ne sert qu’à départager audio et vidéo dans un même conteneur). Un contenu qui n’est reconnu comme rien d’autre est `text/plain; charset=utf-8` s’il est du texte UTF-8, `application/octet-stream` sinon.
- Les images PNG, JPEG, WebP et GIF sont décodées puis ré-encodées par le serveur : métadonnées EXIF, commentaires et données ajoutées en fin de fichier disparaissent ; l’orientation EXIF est appliquée aux pixels avant d’être retirée. JPEG : qualité 90. WebP : ré-encodé sans perte (une animation WebP est réduite à sa première image). GIF : images et palettes recopiées sans perte, animation conservée. Une miniature de 400 pixels au plus sur le grand côté est produite (JPEG, ou PNG si l’image a de la transparence). Une image illisible, de plus de 40 millions de pixels ou de plus de 16 384 pixels de côté est refusée (400).
- `DELETE /uploads/{attachment_id}` annule un envoi en attente de l’appelant (404 sinon).

### Envoi fragmenté avec reprise (J59a)

Un fichier de plus de 10 Mio s’envoie en morceaux, dans une session qui survit aux coupures réseau, au rechargement de la page et au redémarrage du serveur. La taille maximale d’un fichier est le plus petit de `max_file_bytes` (réglage d’administration) et du plafond de l’hébergeur `RCORD_MAX_UPLOAD_MB` (50 Mio par défaut, 500 Mio au plus) ; `account.max_file_bytes` et `instance.max_file_bytes` renvoient déjà cette valeur effective. Aucune route ne charge le fichier entier en mémoire : chaque morceau est écrit à sa place dans un fichier `.part` taillé d’avance, et l’empreinte finale est recalculée en lisant le disque par blocs de 1 Mio.

- `GET /uploads/limits` → `{ max_file_bytes, ceiling_bytes, direct_max_bytes, chunk_min_bytes, chunk_max_bytes, allowance_bytes, storage_quota_bytes, storage_remaining_bytes, open_sessions, sessions_max }`. `allowance_bytes` est ce que l’appelant peut encore envoyer en un fichier (taille maximale, quota personnel et quota de l’instance, envois en cours déduits) ; `storage_quota_bytes` et `storage_remaining_bytes` valent `null` sans quota personnel.
- `POST /uploads/sessions` avec `{ filename, total_size, chunk_size, sha256, channel_id | dm_id, encrypted?, spoiler?, content_type? }` (champ inconnu : 400). `chunk_size` de 2 à 5 Mio ; `sha256` en 64 caractères hexadécimaux (empreinte du fichier tel qu’il sera envoyé, donc du chiffré pour un fichier chiffré) ; exactement un de `channel_id` et `dm_id`. Mêmes autorisations que `POST /uploads` (`ATTACH_FILES` dans le salon, destinataire du message privé, exclusion temporaire, règlement) ; `encrypted: true` seulement vers une conversation secrète, où il est obligatoire. La taille entière est réservée sur les quotas dès l’ouverture, dans la même transaction que le compte des sessions : 413 si le fichier dépasse la taille maximale, 413 `40063` si un quota ne le permet pas, 400 `40148` au-delà de 10 sessions ouvertes, 413 si le disque du serveur n’a pas la taille du fichier plus 64 Mio de marge. Réponse : la session `{ id, filename, content_type, total_size, chunk_size, chunk_count, sha256, channel_id, dm_id, encrypted, spoiler, received, received_bytes, state, created_at, expires_at, attachment? }`, `state` valant `open`, `completing` ou `done`.
- `PUT /uploads/sessions/{id}/chunks/{index}` avec le morceau brut (`application/octet-stream`). Le corps doit faire exactement la taille du morceau (`chunk_size`, le dernier peut être plus court) : 413 s’il est plus long, 400 s’il est plus court ou coupé en route, et la limite de corps de la route est d’un morceau (5 Mio et 64 Kio). Un morceau déjà reçu est accepté s’il est identique octet pour octet (même SHA-256) et refusé sinon (400 `40149`). Trois morceaux au plus en vol par session, et jamais deux fois le même index en même temps (429). Les morceaux arrivent dans n’importe quel ordre. Réponse `{ index, received_count, received_bytes, expires_at }`.
- `GET /uploads/sessions/{id}` relit la session (morceaux reçus, état, pièce jointe une fois terminée) : c’est par elle qu’un client reprend après une coupure. `GET /uploads/sessions` liste les sessions de l’appelant. Une session d’autrui répond 404.
- `POST /uploads/sessions/{id}/complete` vérifie que tous les morceaux sont là (400 `40151` sinon), recalcule le SHA-256 en flux (400 `40150` s’il diffère : la session et son fichier sont supprimés), relit les autorisations, détermine le type d’après les octets (sauf pour un fichier chiffré, toujours `application/octet-stream`), applique le même traitement des médias que `POST /uploads`, puis promeut le fichier en pièce jointe en attente, de façon atomique. Réponse : la pièce jointe, à rattacher par `attachment_ids` comme un envoi direct. La finalisation continue même si le client se déconnecte ; une seconde demande du propriétaire pendant ce temps répond 400 et le client relit la session ; la session d’un autre compte répond toujours 404, finalisation en cours ou non.
- `DELETE /uploads/sessions/{id}` annule une session ouverte, supprime son fichier et rend le quota (400 pendant une finalisation).
- Expiration : une session sans morceau reçu depuis 2 heures, ou ouverte depuis plus de 24 heures, est supprimée avec son fichier et son quota par le balayage périodique du serveur ; au démarrage, une finalisation interrompue par un arrêt repasse à `open` et les fichiers `.part` sans session sont effacés.
- Limites : `POST /uploads/sessions` partage le seau par adresse de `POST /uploads` ; par utilisateur, 30 ouvertures par 10 minutes, 3 000 morceaux par 2 minutes et 60 finalisations par 10 minutes (429).
- Codes ajoutés par J59a : 40148 trop d’envois en cours, 40149 morceau déjà reçu avec un autre contenu, 40150 fichier reçu différent de son empreinte, 40151 morceaux manquants.

#### Fichiers chiffrés par morceaux (format 2)

Dans une conversation secrète, un fichier de plus de 10 Mio est chiffré sur l’appareil, morceau par morceau, au format « RCF2 » : en-tête de 24 octets (`RCF2`, taille d’un enregistrement en 32 bits gros-boutiste, identifiant aléatoire du fichier sur 16 octets), puis des enregistrements de 1 Mio de clair suivis chacun de leur étiquette AES-GCM de 16 octets. Le nonce d’un enregistrement est le nonce de base du fichier dont les octets 4 à 12 sont combinés par OU exclusif avec son numéro ; les données associées couvrent `rcord-file-v2:` et l’identifiant de la conversation, l’en-tête, le numéro de l’enregistrement et un octet qui marque le dernier : un enregistrement déplacé, retiré, ajouté, tronqué ou venu d’un autre fichier est refusé. La clé (aléatoire, propre au fichier), le nonce de base, l’identifiant, la taille d’enregistrement et le SHA-256 du chiffré voyagent dans l’enveloppe chiffrée du message (`format: 2`, `fid`, `chunk`) ; le serveur ne voit que le chiffré. Le déchiffrement se fait en flux, pour l’aperçu comme pour l’enregistrement ; les fichiers chiffrés d’avant J59a (un seul bloc AES-GCM, sans `format`) restent lisibles.
- `url` et `thumb_url` sont des chemins relatifs signés : `/api/v1/attachments/{id}/download?exp=<secondes Unix>&sig=<HMAC-SHA256 hexadécimal>` et la même forme avec `thumb=1`. Ils se chargent **sans en-tête `Authorization`**, donc depuis une balise `<img>`, `<audio>` ou `<video>`. La signature couvre l’identifiant, la variante et l’expiration ; le serveur ne délivre ces liens qu’à un appelant dont il vient de vérifier l’accès (`VIEW_CHANNEL` dans le salon, ou destinataire du message privé), dans les messages renvoyés, dans les événements gateway filtrés de la même façon, et par les routes ci-dessous. Un lien reste valable entre une et deux fois `RCORD_ATTACHMENT_URL_TTL_SECS` (3600 par défaut) et reste identique pendant une période, ce qui permet au navigateur de le garder en cache. Signature invalide ou lien expiré : 403 ; message supprimé ou envoi annulé : 404. Depuis J15, la signature couvre aussi un tampon d’accès : un aléa tiré au démarrage du serveur, un compteur global et, pour un fichier de salon, un compteur propre à sa guilde. Le compteur d’une guilde avance à chaque événement qui peut retirer un accès (`GUILD_UPDATE`, `GUILD_MEMBER_UPDATE`, `GUILD_ROLE_UPDATE`, `GUILD_ROLE_DELETE`, `CHANNEL_DELETE`, `CHANNEL_OVERWRITE_UPDATE`, `CHANNEL_OVERWRITE_DELETE`, départ, expulsion ou bannissement d’un membre, suppression de la guilde) ; le compteur global avance quand un administrateur désactive un compte ou réinitialise son mot de passe. Tous les liens déjà délivrés pour cette guilde (ou tous les liens, pour le compteur global ou un redémarrage) répondent alors 403 avant leur échéance ; le format du lien ne change pas. Le client redemande les liens d’un message par la route ci-dessous quand un média échoue. La vérification de la signature précède toujours la recherche du fichier : un lien supprimé ne répond 404 qu’à une signature valide.
- `GET /channels/{id}/messages/{id}/attachments` et `GET /dms/{id}/messages/{id}/attachments` renvoient les pièces jointes d’un message avec des liens neufs : c’est ainsi qu’un client remplace un lien expiré.
- `GET /attachments/{id}` sert le fichier original avec l’en-tête `Authorization`, après vérification de l’accès.
- Les deux routes de téléchargement gèrent `Range` (lecture et déplacement dans un média) et répondent avec `X-Content-Type-Options: nosniff`, `Content-Security-Policy: default-src 'none'; img-src 'self'; media-src 'self'; style-src 'unsafe-inline'; sandbox` et `Content-Disposition`. Ce dernier vaut `inline` seulement pour les images ré-encodées (`image/png`, `image/jpeg`, `image/gif`, `image/webp`), leurs miniatures, et les médias reconnus (`audio/mpeg`, `audio/ogg`, `audio/wav`, `audio/flac`, `audio/mp4`, `audio/aac`, `audio/webm`, `video/mp4`, `video/webm`, `video/ogg`) ; tout le reste, HTML et SVG compris, est servi en `attachment`.
- La signature utilise `RCORD_ATTACHMENT_URL_SECRET` (32 octets au moins). Vide, un secret aléatoire est tiré au démarrage : les liens déjà délivrés cessent alors de fonctionner à chaque redémarrage et les clients en redemandent.

## États de lecture

Un état de lecture est `{ channel_id, guild_id, last_read_message_id, last_message_id, mention_count, unread_count }`. `guild_id` vaut `null` pour un message privé. Un salon est non lu quand `last_message_id` existe et dépasse `last_read_message_id` (ou que ce dernier vaut `null`). `mention_count` compte les mentions non lues d’un salon ; `unread_count` compte les messages non lus d’un message privé.

- `GET /read-states` renvoie un état par salon textuel où l’appelant a `VIEW_CHANNEL` et un par message privé. Le même tableau est fourni dans `READY`.
- `POST /channels/{id}/ack` avec `{ "message_id" }` (corps facultatif) marque le salon comme lu jusqu’à ce message, ou jusqu’au dernier message sans `message_id` ; un identifiant au-delà du dernier message est ramené à celui-ci. `mention_count` est recompté sur les messages qui restent après ce point (mention nominative, rôle détenu, `@everyone` ou `@here`) : il vaut donc 0 quand tout est lu, et un acquittement parti en retard n’efface pas une mention arrivée entre-temps. Renvoie l’état et émet `MESSAGE_ACK` vers toutes les sessions de l’appelant. Depuis J38, un salon vocal (ou une conférence) garde aussi l’état de lecture de son chat texte ; 400 pour une catégorie.
- `POST /dms/{id}/ack` fait de même pour un message privé et recalcule `unread_count`.
- `POST /guilds/{id}/ack` (J19, corps ignoré) marque comme lus, en une transaction, tous les salons textuels et, depuis J38, vocaux de la guilde où l’appelant a `VIEW_CHANNEL` (permissions héritées de la catégorie comprises) : `last_read_message_id` passe au dernier message et `mention_count` à 0. Renvoie `{ guild_id, read_states }`, un état par salon visible, et émet un `MESSAGE_ACK` par salon dont l’état a réellement changé (aucun pour un serveur déjà lu). Les salons cachés à l’appelant ne sont ni touchés ni cités. 404 pour qui n’est pas membre ; même compteur de débit que les deux routes précédentes.
- Envoyer un message avance l’état de lecture de son auteur jusqu’à ce message. Dans un message privé, chaque autre destinataire voit `unread_count` augmenter de 1.
- La migration `0009` marque comme lus tous les salons et messages privés existants. Quitter une guilde supprime les états de lecture de ses salons.

## Indicateur d’écriture

`POST /channels/{id}/typing` et `POST /dms/{id}/typing` (sans corps) émettent `TYPING_START` : vers les membres qui ont `VIEW_CHANNEL` dans le salon, ou vers les autres destinataires du message privé. Un client le renvoie au plus toutes les 8 secondes pendant la frappe et affiche l’indicateur une dizaine de secondes.

## Invitations

- `POST /guilds/{id}/invites` : voir « Entrées ». Renvoie `{ code, guild_id }`.
- `GET /guilds/{id}/invites` renvoie les invitations encore utilisables (ni expirées, ni épuisées), de la plus récente à la plus ancienne : `{ code, guild_id, inviter_id, max_uses, uses, expires_at, created_at }`, les deux dates en secondes Unix, `max_uses` et `expires_at` à `null` quand il n’y a pas de limite. Un membre sans `MANAGE_GUILD` ne voit que les siennes.
- `DELETE /guilds/{id}/invites/{code}` révoque une invitation de la guilde, utilisable ou non : 404 pour un code inconnu, 403 pour l’invitation d’un autre sans `MANAGE_GUILD`. Le code cesse aussitôt de fonctionner.
- `GET /invites/{code}` (J17), **sans authentification** : aperçu d’une invitation encore utilisable, `InvitePreview` : `{ code, guild_id, guild_name, guild_icon_url, guild_banner_url, member_count, online_count, inviter_name, expires_at, max_uses, uses }`. `guild_icon_url` et `guild_banner_url` sont les chemins publics `/api/v1/avatars/…` de la guilde, ou `null` ; `member_count` compte les membres, `online_count` ceux qui ont au moins une connexion au gateway avec un statut autre qu’invisible ; `inviter_name` est le nom affiché de l’auteur de l’invitation, sinon son nom d’utilisateur (`null` si le compte n’existe plus) ; `expires_at` est en secondes Unix, `null` sans échéance, `max_uses` `null` sans limite. 404 pour un code inconnu, mal formé, expiré, épuisé ou révoqué : rien ne distingue ces cas. Le code est le seul secret : qui le détient voit le nom, les images et les compteurs de la guilde, rien d’autre (ni salons, ni membres). Un jeton présenté est ignoré. Seau propre par adresse (voir « Limites de débit »).
- `POST /invites/{code}` et `POST /invites/{code}/accept` renvoient depuis J17 `InviteAcceptance` : `{ code, guild_id, guild, joined }`, où `guild` est la guilde complète (`{ id, name, owner_id, icon_url, banner_url }`) et `joined` vaut `true` quand l’appel a créé l’adhésion. Les champs `code` et `guild_id` d’avant J17 sont inchangés : un client qui ne lit qu’eux continue de fonctionner. L’acceptation est idempotente : un appelant déjà membre reçoit 200 avec `joined: false`, sans consommer d’utilisation ni émettre `GUILD_MEMBER_ADD`, même si l’invitation est entre-temps expirée ou épuisée (il faut seulement que le code existe encore) ; `GUILD_CREATE` lui est renvoyé à chaque appel. Un non-membre reçoit 404 pour une invitation inconnue, expirée ou épuisée, 403 s’il est banni.
- Lien d’invitation (J17) : `<origine du serveur>/invite/<code>`, par exemple `https://pi.tailnet.ts.net/invite/0123456789abcdef`, et, pour l’application de bureau Windows, `rcord://invite/<code>`. Quand `RCORD_UI_DIR` est posé, `GET /invite/{code}` sert la page de l’interface (voir « Interface installable ») ; derrière Caddy, la même adresse est réécrite vers `index.html`.

## Profils

Un utilisateur est `{ id, username, display_name, avatar_url, banner_url, bio, custom_status }`. `POST /auth/login`, `GET /users/me`, `GET /users/{id}`, `GET /guilds/{id}/members` et les listes d’amis ou de destinataires renvoient cette forme. `custom_status` n’est rempli que dans la fiche que le titulaire reçoit de lui-même ; partout ailleurs il vaut `null`, et le statut personnalisé des autres se lit dans leur présence, qui le cache quand ils sont Invisibles ou absents.

Depuis la finalisation de J15, `GET /users/{id}` ne renvoie le profil qu’à soi-même, à un ami (amitié acceptée, pas une demande en attente) ou à un membre d’un serveur commun ; pour tout autre compte, la réponse est 404, identique à celle d’un identifiant inconnu. Un compte supprimé reste lisible par tous sous sa forme anonymisée (« Utilisateur supprimé », sans aucune donnée), pour que ses anciens messages gardent un nom. Profil d’auteur (correctif de J15) : pour tout autre compte qui a écrit un message non supprimé dans un salon que l’appelant peut voir (membre de son serveur et permission `VIEW_CHANNEL`, 64 salons examinés au plus), la réponse est 200 avec un profil réduit, `{ id, username, display_name, avatar_url }`, `banner_url`, `bio` et `custom_status` à `null` : l’auteur parti d’un serveur garde ainsi son nom et son avatar sur ses anciens messages. Un salon que l’appelant ne voit plus ne donne rien ; sans aucun lien, la réponse reste 404. La recherche passe par l’index partiel `idx_messages_author` (migration `0019`).

`PATCH /users/me` ne modifie que les champs présents dans le corps ; `null` ou une chaîne vide efface le champ. `display_name` : 32 caractères au plus. `bio` : 190 caractères au plus, retours à la ligne admis. `custom_status` : 128 caractères au plus, sur une ligne. `avatar_url` et `banner_url` : depuis J15, seulement `null` ou une chaîne vide (retrait) ; toute URL répond 400, les images s’envoyant en fichiers (`POST /users/@me/avatar`, `POST /users/@me/banner`). La migration `0018` efface les URL externes (`http://`, `https://`, `//`) déjà enregistrées pour les avatars, bannières et icônes. Une valeur hors limites répond 400. Chaque modification émet `USER_UPDATE` vers l’utilisateur, les membres de ses guildes et ses amis.

`avatar_url` peut aussi être un chemin relatif au serveur, `/api/v1/avatars/{name}`, posé uniquement par `POST /users/@me/avatar` (voir « Compte ») ; le client le préfixe par l’adresse du serveur. Un compte supprimé garde son identifiant, s’appelle `deleted:{id}` et a pour `display_name` « Utilisateur supprimé », les autres champs à `null`.

### Statut personnalisé et activités (J26)

`GET /users/{id}/profile` est un alias de `GET /users/{id}`. Depuis J26, la réponse porte `presence` quand l’appelant voit la présence de ce compte : `{ status, custom_status, activities }`, avec `custom_status` `{ text, emoji, expires_at }` ou `null`, et `activities` (forme de l’opcode 3 du gateway). `presence` manque pour un compte hors ligne ou Invisible, pour un profil d’auteur réduit, et ne porte les activités d’un non-ami que s’il les partage sur les serveurs. À soi-même, `presence` est toujours présent et complet, même Invisible.

`PUT /users/@me/status` : corps `{ "status"?, "custom_status"?, "activities"?, "activities_in_guilds"? }`, au moins un des trois premiers (400 sinon), mêmes règles et mêmes bornes que l’opcode 3 du gateway (`docs/protocol/gateway.md`, « Présence ») ; `"custom_status": null` efface le statut, un statut sans texte ni emoji aussi. 400 pour un texte de plus de 128 caractères, un emoji de plus de 32 ou avec une espace, une échéance passée ou à plus de sept jours, plus de deux activités, un `app_icon_hint` qui n’est pas une étiquette, des heures hors bornes ; 400 aussi pour des activités envoyées par une session sans connexion gateway ouverte. Débit : 10 changements par minute (statut et statut personnalisé), 12 par 10 s pour un corps qui ne porte que des activités ; au-delà, 429. Réponse : la vue complète de l’appelant `{ status, custom_status, activities }`. Un changement de statut personnalisé émet `PRESENCE_UPDATE` et, si le texte change, `USER_UPDATE` vers les seuls appareils du titulaire (sa fiche porte le texte dans `custom_status`). `PATCH /users/me` avec `custom_status` règle le texte du statut personnalisé sans échéance, garde l’emoji et émet aussi `PRESENCE_UPDATE`.

## Amis

Une relation est `{ user, kind, status }` avec `kind` parmi `pending_out`, `pending_in`, `friend`, `blocked` ; `status` (présence) n’est renseigné que pour un ami. Les deux lignes symétriques d’une demande sont écrites dans une même transaction.

- `GET /friends` : relations de l’appelant.
- `POST /friends` avec `{ "username" }` ou `{ "user_id" }` : crée `pending_out` chez l’appelant et `pending_in` chez la cible. Si la cible avait déjà envoyé une demande, les deux lignes passent à `friend`. Répond 400 pour soi-même ou pour un utilisateur que l’appelant a bloqué, 403 si la cible a bloqué l’appelant, 404 pour un utilisateur inconnu. 1000 relations au plus par utilisateur.
- `PUT /friends/{user_id}` : accepte une demande reçue (404 s’il n’y en a pas).
- `DELETE /friends/{user_id}` : refuse, annule, retire un ami ou débloque.
- `PUT /friends/{user_id}/block` : bloque ; la relation de l’autre utilisateur vers l’appelant est supprimée, sauf s’il l’a lui-même bloqué.

Chaque changement émet `FRIEND_UPDATE` vers les utilisateurs concernés.

## Messages privés

Un salon privé est `{ id, is_group, name, recipients }`, `recipients` comprenant l’appelant. Un message privé est `{ id, dm_id, author_id, content, edited, reply_to, pinned, reactions, attachments, mentions, mention_roles, mention_everyone }` : les mêmes champs qu’un message de salon, `mention_roles` restant vide.

- `POST /dms` avec `{ "recipient_ids": [...], "name" }`. Un seul destinataire : renvoie le salon 1 à 1 existant ou le crée ; il faut être ami avec lui ou partager une guilde, et qu’aucun des deux n’ait bloqué l’autre (403 sinon). De deux à neuf destinataires : crée un groupe, dont tous les destinataires doivent être des amis de l’appelant ; `name` est facultatif (64 caractères au plus).
- `GET /dms` : salons de l’appelant, du plus récemment actif au plus ancien.
- `GET /dms/{id}/messages?limit=&before=&after=&around=` : mêmes fenêtres que pour un salon.
- `POST /dms/{id}/messages` avec `{ "content", "reply_to", "attachment_ids" }` (`reply_to_id` est accepté à la place de `reply_to`) : émet `DM_MESSAGE_CREATE` vers chaque destinataire. Répond 403 dans un salon 1 à 1 dont l’un des deux membres a bloqué l’autre, 400 si `reply_to` ne désigne pas un message de la conversation.
- `PATCH /dms/{id}/messages/{id}` avec `{ "content" }` : réservé à l’auteur (403 sinon) ; renvoie le message et émet `DM_MESSAGE_UPDATE`. Depuis J18, `{ "suppress_embeds": true|false }` est accepté de la même façon, toujours pour l’auteur seul (400 si le corps ne porte ni `content` ni `suppress_embeds`).
- `DELETE /dms/{id}/messages/{id}` : réservé à l’auteur ; émet `DM_MESSAGE_DELETE`, retire les pièces jointes du disque et recalcule les compteurs de non-lus.
- `PUT`, `DELETE` et `GET /dms/{id}/messages/{id}/reactions/{emoji}` : mêmes règles et mêmes réponses que pour un salon ; émettent `DM_REACTION_ADD` et `DM_REACTION_REMOVE`.
- `GET /dms/{id}/pins`, `PUT` et `DELETE /dms/{id}/pins/{message_id}` : tout destinataire peut épingler, 50 messages au plus ; émettent `DM_PINS_UPDATE`.
- Seuls les destinataires sont mentionnables ; `@everyone` et `@here` y sont toujours acceptés.

- `POST /dms/{id}/call/ring` (sans corps, depuis J10) : refait sonner les destinataires absents de l’appel en cours, sauf ceux qui ont un blocage avec l’appelant ; 400 si l’appelant n’est pas dans l’appel du message privé, 403 dans un message privé 1 à 1 bloqué. Réponse : l’état de l’appel (`dm_id`, `caller_id`, `ringing`, `participants`), aussi diffusé en `CALL_RINGING` ; un nouveau délai de 45 secondes commence.
- `POST /dms/{id}/call/decline` (sans corps) : arrête la sonnerie pour l’appelant sans couper l’appel des autres. Réponse : l’état de l’appel, diffusé en `CALL_UPDATE`, ou `null` s’il n’y a pas d’appel ou si ce refus le termine (tous les sonnés ont refusé et l’appelant est seul : `CALL_ENDED` avec `reason: "declined"`).

Un utilisateur qui n’est pas destinataire reçoit 404.

- `GET /dms/search?q=&dm_id=&sort=&limit=&offset=` (J13, F-SRCH-03) : mêmes paramètres, mêmes bornes et même forme de réponse que la recherche d’une guilde (`{ total, offset, limit, hits: [{ message, score }] }`, `message` étant un message privé complet), sur l’index FTS5 `dm_messages_fts` (migration `0017`). Sans `dm_id`, toutes les conversations dont l’appelant est destinataire sont parcourues ; `dm_id` restreint à une conversation, 404 si l’appelant n’en est pas destinataire. Le contrôle d’accès est fait dans la requête SQL elle-même (jointure sur `dm_recipients`), quel que soit le chemin choisi : jusqu’à 64 conversations, la liste des conversations est aussi poussée dans l’expression FTS5 (`{content} : (…) AND {dm_id} : ("…" OR …)`), au-delà la jointure seule filtre. Les mots tapés ne portent que sur la colonne `content`. Même seau de débit que la recherche de guilde (30 recherches par 10 secondes et par utilisateur). Pour ouvrir un résultat dans son contexte : `GET /dms/{dm_id}/messages?around={id}`.

## Sondages (J13)

Un message de salon ou privé peut porter un sondage : `POST /channels/{id}/messages` et `POST /dms/{id}/messages` acceptent `poll: { question, answers, allow_multiselect }`. `question` fait 1 à 300 caractères, `answers` compte 2 à 10 réponses distinctes de 1 à 55 caractères (espaces de bord retirés) ; 400 sinon. Un message qui porte un sondage peut avoir un `content` vide, à l’envoi comme à l’édition ; le sondage lui-même ne se modifie pas. Le sondage n’a pas d’échéance : il reste ouvert tant que le message existe.

Le message renvoyé, `MESSAGE_CREATE`, `DM_MESSAGE_CREATE`, l’historique, les épingles, la recherche et les signets portent alors `poll: { question, answers: [{ answer_id, text, votes, me_voted }], allow_multiselect, voters }` : `answer_id` va de 1 à 10 dans l’ordre des réponses, `votes` compte les voix de chaque réponse, `voters` les votants distincts, `me_voted` dit si l’appelant a choisi cette réponse. Un message sans sondage n’a pas de champ `poll`.

- `PUT /channels/{id}/messages/{message_id}/poll/votes` et `PUT /dms/{id}/messages/{message_id}/poll/votes` avec `{ "answer_ids": [...] }` : remplace le vote de l’appelant ; une liste vide le retire. 400 si une réponse n’existe pas ou si plusieurs réponses sont données à un sondage à choix unique ; 404 si le message n’a pas de sondage. Réponse : le sondage vu par l’appelant. Émet `POLL_VOTE_UPDATE`. Contrôles : `VIEW_CHANNEL` et pas d’exclusion temporaire dans un salon, destinataire et pas de blocage en 1 à 1 dans un message privé ; 20 votes par 10 secondes et par utilisateur.
- Supprimer le message supprime son sondage et ses votes ; supprimer le compte supprime ses votes (sans événement) ; l’export (`GET /users/@me/export`) les contient dans `poll_votes: [{ message_id, answer_ids }]`.

## Signets (J13, appelés « Messages enregistrés » jusqu’à J28)

Signets personnels, gardés par le serveur et donc retrouvés sur tous les appareils.

- `POST /users/@me/bookmarks` avec `{ "channel_id" | "dm_id", "message_id", "attachment_id" }` : enregistre un message, ou un de ses fichiers si `attachment_id` est donné (400 s’il n’appartient pas au message). Exactement un de `channel_id` et `dm_id` (400 sinon) ; l’appelant doit voir le message (404 sinon). Enregistrer deux fois la même cible renvoie le signet existant, sans événement. 1 000 signets au plus (400 au-delà) ; 30 créations ou retraits par minute. Réponse : le signet, émis aussi en `BOOKMARK_CREATE` vers les autres connexions de l’appelant.
- Forme d’un signet : `{ id, message_id, attachment_id, created_at, kind, … }` avec `kind: "channel"`, `guild_id` et `message` (message de salon complet), ou `kind: "dm"` et `message` (message privé complet) ; `created_at` en millisecondes Unix ; les URL des pièces jointes sont signées au moment de la lecture.
- `GET /users/@me/bookmarks?before=&limit=` : du plus récent au plus ancien, `limit` de 1 à 100 (50 par défaut), `before` = identifiant de signet pour la page suivante. Les signets d’un message supprimé disparaissent ; ceux d’un salon que l’appelant ne voit plus (guilde quittée, `VIEW_CHANNEL` retiré) ou d’une conversation dont il n’est plus destinataire sont masqués, pas effacés, et reviennent avec l’accès.
- `DELETE /users/@me/bookmarks/{bookmark_id}` : 404 si le signet n’est pas à l’appelant ; émet `BOOKMARK_DELETE`.
- `READY.bookmarks` donne les clés `{ id, message_id, attachment_id }` de tous les signets (pour l’état des boutons). Supprimer le compte supprime ses signets ; l’export les contient dans `bookmarks: [{ id, message_id, direct, attachment_id, created_at }]`.

## Réactions et épingles

Un message porte `pinned` et `reactions`, liste de `{ emoji, count, me }` dans l’ordre de première apparition. Depuis J58b, chaque entrée porte aussi `count_details: { normal, burst }` et `me_burst` (voir « Super Réactions (J58b) ») ; `count` reste le total des deux sortes.

- `PUT` et `DELETE /channels/{id}/messages/{id}/reactions/{emoji}` : `emoji` encodé dans l’URL, 32 octets au plus, sans espace ni caractère ASCII seul. 20 emojis différents au plus par message. Les deux appels renvoient les compteurs à jour et émettent `REACTION_ADD` ou `REACTION_REMOVE` ; ajouter deux fois la même réaction est sans effet, retirer une réaction absente répond 404. Depuis J12, `emoji` peut aussi être un emoji personnalisé `<:nom:id>` d’une guilde dont l’utilisateur est membre (voir « Emojis personnalisés »), dans les salons comme dans les messages privés.
- `PUT` et `DELETE /channels/{id}/pins/{message_id}` : 50 messages épinglés au plus par salon ; émettent `CHANNEL_PINS_UPDATE` quand l’état change. Supprimer un message le désépingle.
- `GET /channels/{id}/pins` : messages épinglés, du plus récent au plus ancien.
- `GET /channels/{id}/messages/{id}/reactions/{emoji}` renvoie `{ emoji, count, users }` : `count` est le nombre total de réactions, `users` les 100 premiers utilisateurs à avoir réagi, dans l’ordre.

## Rôles et permissions de salon

Un rôle est `{ id, guild_id, name, permissions, position, color, hoist }`, plus `mentionable` (J20), `style` et `color_secondary` (J64b) : `color` est un entier RGB (0 à 16777215), `hoist` demande l’affichage séparé des membres, `position` va de 0 à 1000 et `permissions` est le masque de `rcord-proto::Permissions`. `MENTION_EVERYONE` (bit 15, valeur 32768) autorise `@everyone` et `@here` ; il ne fait pas partie des permissions de départ. `MUTE_MEMBERS` (bit 5, 32), `MOVE_MEMBERS` (bit 6, 64) et `DEAFEN_MEMBERS` (bit 16, 65536) règlent la modération vocale ; aucun n’est dans les permissions de départ.

Le rôle « tout le monde » : chaque guilde possède un rôle de base, ligne réelle de la table `roles`, créé avec la guilde (et par la migration `0008` pour les guildes plus anciennes). Son identifiant est celui de la guilde, son nom `@everyone`, sa position 0. Tous les membres le détiennent sans qu’il leur soit attribué : il n’apparaît pas dans `member-roles`. Ses permissions sont le point de départ de chaque membre ; à la création elles valent `VIEW_CHANNEL`, `SEND_MESSAGES`, `CONNECT`, `SPEAK`, `ATTACH_FILES` et `ADD_REACTIONS`, et elles se modifient comme celles d’un autre rôle.

- `GET /guilds/{id}/roles` renvoie les rôles par position décroissante, le rôle « tout le monde » en dernier.
- `POST /guilds/{id}/roles` et `PATCH …/roles/{role_id}` prennent `{ name, color, hoist, position, permissions }` ; à la modification, les champs absents sont conservés. 250 rôles au plus par guilde, rôle « tout le monde » compris. Émettent `GUILD_ROLE_CREATE` et `GUILD_ROLE_UPDATE`.
- Rôle « tout le monde » : seul `permissions` se modifie (un autre champ changé répond 400) ; il ne peut être ni supprimé, ni attribué, ni retiré (400).
- `DELETE …/roles/{role_id}` supprime le rôle, ses attributions et ses réglages de salon, et émet `GUILD_ROLE_DELETE`.
- Hiérarchie : en dehors du propriétaire, on ne crée, modifie, supprime ou attribue que des rôles de position strictement inférieure à celle de son rôle le plus haut, et on n’accorde que des permissions que l’on détient (403 sinon). Le rôle « tout le monde » est en position 0 : il faut un rôle de position 1 ou plus pour en changer les permissions.
- `GET /guilds/{id}/member-roles` renvoie `[{ user_id, role_ids }]` ; `PUT` et `DELETE …/members/{user_id}/roles/{role_id}` attribuent ou retirent un rôle et émettent `GUILD_MEMBER_UPDATE` quand la liste change.
- `GET /guilds/{id}/overwrites` (J16) rend en une requête les réglages de tous les salons de la guilde, même forme que `GET /channels/{id}/overwrites` (`channel_id`, `target_id`, `target_kind`, `allow`, `deny`), triés par salon puis par cible ; 404 pour qui n’est pas membre. Depuis le lot 5, elle ne rend que les réglages des salons que le lecteur voit, et `GET /channels/{id}/overwrites` répond 404 pour un salon qu’il ne voit pas. L’interface s’en sert pour marquer d’un cadenas les salons dont le rôle « tout le monde » (cible égale à l’identifiant de la guilde) se voit refuser `VIEW_CHANNEL`, puis suit `CHANNEL_OVERWRITE_UPDATE` et `CHANNEL_OVERWRITE_DELETE`.
- `PUT /channels/{id}/overwrites/{target_id}` avec `{ "target_kind": "role" | "member", "allow", "deny" }`. `target_id` est un rôle de la guilde — le rôle « tout le monde » compris, donc l’identifiant de la guilde pour viser tous les membres — ou un membre ; une cible inconnue répond 404. `allow` et `deny` sont disjoints et limités aux permissions de salon — `VIEW_CHANNEL`, `SEND_MESSAGES`, `MANAGE_MESSAGES`, `CONNECT`, `SPEAK`, `MUTE_MEMBERS`, `DEAFEN_MEMBERS`, `MOVE_MEMBERS`, `ATTACH_FILES`, `ADD_REACTIONS`, `STREAM` et `MENTION_EVERYONE` (`ADMINISTRATOR`, `MANAGE_GUILD`, `MANAGE_CHANNELS`, `KICK_MEMBERS` et `BAN_MEMBERS` sont refusées) ; deux masques vides suppriment le réglage. Émet `CHANNEL_OVERWRITE_UPDATE`, ou `CHANNEL_OVERWRITE_DELETE` quand le réglage disparaît ; `DELETE` émet `CHANNEL_OVERWRITE_DELETE`.
- Permissions effectives dans un salon : celles de la guilde, c’est-à-dire les permissions du rôle « tout le monde » réunies à celles des rôles du membre (propriétaire et `ADMINISTRATOR` : toutes, sans réglage possible), puis le réglage de salon du rôle « tout le monde », puis l’union des réglages des autres rôles du membre, puis son réglage personnel ; à chaque étape `deny` est retiré avant d’ajouter `allow`. Sans `VIEW_CHANNEL`, aucune permission n’est accordée. `GET /channels/{id}/permissions` renvoie `{ channel_id, permissions }` pour l’appelant.
- Héritage de catégorie (J19) : les réglages d’un salon placé dans une catégorie sont ceux de la catégorie, affinés par les siens. Pour chaque cible (rôle ou membre), le réglage du salon s’applique par-dessus celui de la catégorie, permission par permission : `allow = (allow de la catégorie − deny du salon) ∪ allow du salon`, `deny = (deny de la catégorie − allow du salon) ∪ deny du salon` ; une cible réglée d’un seul côté garde ce réglage. Le calcul ci-dessus (rôle « tout le monde », rôles, membre) se fait ensuite une seule fois sur la liste ainsi obtenue : un refus posé sur un membre par la catégorie n’est donc pas levé par une autorisation donnée à tous dans le salon. Un salon sans réglage propre suit entièrement sa catégorie (« synchronisé »). Le calcul vaut partout : routes REST, filtrage des événements de salon, mentions, recherche, états de lecture, signets et voix. `GET /channels/{id}/overwrites` ne renvoie toujours que les réglages propres au salon ; ceux de la catégorie se lisent par la même route sur `parent_id`.
- `POST /channels/{id}/sync-permissions` (J19, corps ignoré) supprime tous les réglages propres au salon, qui hérite alors entièrement de sa catégorie, et renvoie les réglages de la catégorie. 400 pour un salon hors catégorie ; 403 sans `MANAGE_CHANNELS`. Quand quelque chose a été supprimé : `CHANNEL_PERMISSIONS_SYNC`, retrait des membres qui n’ont plus accès au salon vocal, et une entrée `overwrite_delete` du journal d’audit (`changes` : `channel_id`, `synced_with`, `removed`).

## Modération vocale

`PATCH /guilds/{id}/voice-states/{user_id}` agit sur un membre de la guilde (404 pour un appelant ou une cible qui n’en est pas membre) :

| Champ | Effet | Permission |
| --- | --- | --- |
| `server_mute` | rend muet côté serveur, ou lève la mesure | `MUTE_MEMBERS` |
| `server_deaf` | met en sourdine côté serveur, ou lève la mesure | `DEAFEN_MEMBERS` |
| `channel_id` | déplace vers un autre salon vocal de la guilde ; si la cible n’a pas le droit d’y entrer (403) ou si ses droits sont illisibles (503, `50005`), elle reste où elle est | `MOVE_MEMBERS` dans le salon actuel, `VIEW_CHANNEL` et `MOVE_MEMBERS` dans la destination |
| `disconnect: true` | retire du salon vocal | `MOVE_MEMBERS` |

- Les permissions sont évaluées dans le salon vocal où se trouve la cible (réglages de salon compris), ou au niveau de la guilde si elle n’est dans aucun salon. `ADMINISTRATOR` et le propriétaire les ont toutes.
- Un modérateur qui ne voit pas le salon où se trouve la cible reçoit la même réponse que si elle n’était pas en vocal : 400 pour `channel_id` et `disconnect`, et pour les sourdines, appliquées comme d’habitude, un état avec `channel_id: null`.
- Hiérarchie : sauf pour soi-même, le propriétaire ne peut être visé par personne, et un autre membre ne vise qu’un membre dont le rôle le plus haut est strictement plus bas que le sien (403 sinon).
- `server_mute` et `server_deaf` sont enregistrés sur le membre, même absent d’un salon vocal, et valent pour ses prochaines arrivées. `channel_id` exige que la cible soit dans un salon vocal de la guilde (400 sinon). `disconnect` agit aussi sur une cible coupée, ou dont la place est suspendue, que son appareil ramènerait dans un salon de la guilde : elle n’y reviendra pas d’elle-même, et les permissions sont évaluées dans ce salon ; 400 si elle n’y est ni présente ni attendue. Les deux ne se combinent pas (400). La destination doit être un salon vocal de la guilde (404, 400) que la cible peut voir et rejoindre (403).
- La réponse est l’état vocal résultant, de la forme de `VOICE_STATE_UPDATE` (`channel_id: null` si la cible n’est dans aucun salon). Le serveur envoie `VOICE_STATE_UPDATE` à ceux qui voient le salon et prévient aussitôt le SFU, qui cesse de relayer le son d’un membre muet et de transmettre celui des autres à un membre en sourdine ; un déplacement ou une déconnexion ferme sa session SFU. Le client déplacé rejoint de lui-même le salon de destination.
- 30 actions par minute et par modérateur.

Éviction automatique : quand un réglage de salon, une modification, suppression, attribution ou retrait de rôle, ou un transfert de propriété retire `VIEW_CHANNEL` ou `CONNECT` à un membre dans le salon vocal où il se trouve, il en est retiré (`VOICE_STATE_UPDATE` avec `channel_id: null`, session SFU fermée).

## Modération du serveur

Permissions de guilde (aucune n’est dans les permissions de départ, aucune ne se règle par salon) : `KICK_MEMBERS` (bit 9, 512), `BAN_MEMBERS` (bit 10, 1024), `MODERATE_MEMBERS` (bit 17, 131072, exclusion temporaire) et `VIEW_AUDIT_LOG` (bit 18, 262144). Le propriétaire et `ADMINISTRATOR` les ont toutes.

Hiérarchie, la même que pour la modération vocale : le propriétaire n’est visé par personne, et un autre modérateur ne vise qu’un membre dont le rôle le plus haut est strictement plus bas que le sien (403). On ne se vise pas soi-même (400). Les motifs (`reason`) sont facultatifs, 512 caractères au plus, retours à la ligne admis (400 au-delà) ; ils sont écrits dans le journal d’audit.

- `DELETE /guilds/{id}/members/{user_id}`, corps facultatif `{ "reason" }` : expulse un membre (404 s’il ne l’est pas). Le serveur envoie `GUILD_DELETE` à l’expulsé (ses connexions cessent aussitôt de recevoir la guilde), le retire de son salon vocal, puis diffuse `GUILD_MEMBER_REMOVE`. L’expulsé peut revenir par une invitation.
- `PUT /guilds/{id}/bans/{user_id}`, corps facultatif `{ "reason", "delete_message_seconds": 0..604800 }` (400 au-delà) : bannit un utilisateur existant (404 sinon), membre ou non ; la hiérarchie ne s’applique qu’à un membre. Un membre banni est expulsé comme ci-dessus, même s’il entre dans la guilde à l’instant où il est banni ; le propriétaire ne peut pas être banni (403), et la propriété ne passe jamais à une personne bannie ; ses messages de la guilde postés pendant les `delete_message_seconds` dernières secondes sont supprimés (pièces jointes comprises) et annoncés par un `MESSAGE_DELETE_BULK` par salon. Bannir de nouveau met à jour le motif et le modérateur. Réponse `GuildBan` : `{ guild_id, user, moderator_id, reason, created_at }`. Émet `GUILD_BAN_ADD` vers les détenteurs de `BAN_MEMBERS`. Un banni reçoit 403 sur `POST /invites/{code}` (et `…/accept`), contrôle répété dans la transaction qui consomme l’invitation.
- `DELETE /guilds/{id}/bans/{user_id}`, corps facultatif `{ "reason" }` : lève le bannissement (404 s’il n’existe pas) ; émet `GUILD_BAN_REMOVE` vers les détenteurs de `BAN_MEMBERS`.
- `GET /guilds/{id}/bans` : bannissements, du plus récent au plus ancien.
- `PATCH /guilds/{id}/members/{user_id}` avec `{ "communication_disabled_until": <secondes Unix> | null, "reason"? }` : exclusion temporaire jusqu’à l’instant donné, au plus 28 jours plus tard (400 si le champ manque, si l’instant est passé ou trop lointain) ; `null` la lève. 404 pour un non-membre ; 403 pour un membre `ADMINISTRATOR`. Tant que l’échéance n’est pas passée, le membre reçoit 403 en envoyant ou en modifiant un message, en écrivant (`typing`), en ajoutant une réaction, en envoyant un fichier vers un salon de la guilde et sur `POST /voice/join` ; il est retiré aussitôt du salon vocal où il se trouve. Il garde la lecture. Réponse et diffusion à la guilde : `GUILD_MEMBER_UPDATE` `{ guild_id, user_id, role_ids, communication_disabled_until }`, ce dernier champ absent quand le membre n’est pas exclu.
- `GET /guilds/{id}/timeouts` : exclusions en cours, `[{ user_id, communication_disabled_until }]`.
- `DELETE /channels/{id}/messages/{id}` par un autre que l’auteur (`MANAGE_MESSAGES` dans le salon) écrit une entrée `message_delete` au journal, sans le contenu du message.
- `POST /channels/{id}/messages/bulk-delete` avec `{ "messages": [ids] }`, de 2 à 100 identifiants distincts (400 sinon) : supprime ceux qui appartiennent au salon et ne sont pas déjà supprimés, même ceux de l’appelant (`MANAGE_MESSAGES` exigé dans tous les cas). Réponse et diffusion aux membres qui voient le salon : `MESSAGE_DELETE_BULK` `{ ids, channel_id, guild_id }`, `ids` ne listant que les messages réellement supprimés.
- 30 actions de modération par minute et par modérateur (expulsions, bannissements, levées, exclusions, suppressions en masse, changements de statut des signalements).

## Journal d’audit

`GET /guilds/{id}/audit-logs?action_type=&actor_id=&target_id=&before=&limit=` (`VIEW_AUDIT_LOG` ; `target_id` depuis J43) renvoie `{ entries, users }` : `entries` du plus récent au plus ancien, `limit` de 1 à 100 (50 par défaut), `before` un identifiant d’entrée pour la page suivante ; `users` donne les utilisateurs cités comme auteur ou cible, y compris ceux qui ont quitté la guilde. Une entrée est `{ id, guild_id, actor_id, target_id, action_type, changes, reason, created_at }`, `changes` étant un objet JSON propre à l’action (ou `null`) et `created_at` en secondes Unix.

| `action_type` | Écrit par | `target_id` | `changes` |
| --- | --- | --- | --- |
| `guild_update` | `PATCH /guilds/{id}` | guilde | `name`, `icon_url` : `{ old, new }` |
| `channel_create`, `channel_update`, `channel_delete` | routes des salons (pas le réordonnancement groupé) | salon | `{ old, new }` (salon complet ou `null`) |
| `overwrite_create`, `overwrite_update`, `overwrite_delete` | réglages de salon (`overwrite_create` depuis J50a) | salon | `channel_id`, `target_id`, `target_kind`, `allow` et `deny` en `{ old, new }` |
| `role_create`, `role_update`, `role_delete` | routes des rôles | rôle | `{ old, new }` |
| `member_role_update` | attribution ou retrait d’un rôle | membre | `added` ou `removed` (liste d’identifiants), `role_name` |
| `member_nick_update` | pseudo d’un membre changé par un modérateur (J43) | membre | `nick` : `{ old, new }` |
| `member_kick` | expulsion | membre | — |
| `member_ban_add` | bannissement | utilisateur | `delete_message_seconds`, `deleted_messages` |
| `member_ban_remove` | levée | utilisateur | — |
| `member_timeout` | exclusion temporaire ou levée | membre | `communication_disabled_until` : `{ old, new }` |
| `member_voice_moderate` | `PATCH /guilds/{id}/voice-states/{user_id}` | membre | `server_mute`, `server_deaf`, `channel_id`, `disconnect` |
| `message_delete` | suppression du message d’autrui | auteur du message | `channel_id`, `message_id` |
| `message_bulk_delete` | suppression en masse | salon | `channel_id`, `count` |
| `message_sensitive_update` | fichiers d’un message marqués sensibles ou non (J63b) | auteur du message | `channel_id`, `message_id`, `sensitive` |
| `sound_create` | `POST /guilds/{id}/sounds` | son | `name`, `duration_ms` |
| `sound_delete` | `DELETE /guilds/{id}/sounds/{sound_id}` | son | `name` |

Chaque entrée écrite est envoyée aux détenteurs de `VIEW_AUDIT_LOG` par `AUDIT_LOG_ENTRY_CREATE`. Une entrée qui ne peut pas être écrite est journalisée par le serveur sans faire échouer l’action déjà accomplie.

## Signalements

- `POST /guilds/{id}/reports` (tout membre) avec `{ "target_user_id"?, "target_message_id"?, "channel_id"?, "reason" }` : au moins une cible (400 sinon), motif de 1 à 512 caractères. Pour un message, l’appelant doit pouvoir le voir (404 sinon), `channel_id` s’il est donné doit être son salon, `target_user_id` s’il est donné doit être son auteur (400), et le contenu du message (2000 caractères au plus) est copié dans le signalement. On ne se signale pas soi-même (400). 10 signalements par 10 minutes.
- Un signalement est `{ id, guild_id, reporter_id, target_user_id, target_message_id, channel_id, message_content, message_spoiler?, reason, status, resolved_by, resolved_at, created_at }`, `status` valant `open`, `resolved` ou `dismissed`. Pour un message d’application ou de robot, `message_content` reprend aussi ses embeds, sa mise en page et le libellé de ses boutons et menus. `message_spoiler: true` (absent sinon) dit que l’extrait vient d’un message voilé (salon Spoiler, ou mise en page dont une partie est masquée) : le client l’affiche sous un voile, dans les signalements du serveur comme dans ceux de l’instance (`GET /admin/reports`).
- `GET /guilds/{id}/reports?status=` et `PATCH /guilds/{id}/reports/{report_id}` avec `{ "status" }` sont réservés aux modérateurs : détenteurs de l’un de `MANAGE_MESSAGES`, `KICK_MEMBERS`, `BAN_MEMBERS`, `MODERATE_MEMBERS` (ou `ADMINISTRATOR`, propriétaire). Repasser un signalement à `open` efface `resolved_by` et `resolved_at`. 200 signalements au plus par liste.
- L’administrateur de l’instance voit ceux de toutes les guildes par `GET /admin/reports?status=`.
- `adult_room: true` (lot 5, absent sinon) : le salon du message était 18+ au moment du signalement ou de sa suppression. Une fois le salon supprimé, `message_content` ne paraît plus pour un lecteur protégé ou sans confirmation d’âge.

## Compte

- `GET /users/@me/account` : `{ user, is_instance_admin, storage_used_bytes, storage_quota_bytes, max_file_bytes, totp_enabled, backup_codes_outdated }` (`backup_codes_outdated`, J15 : vrai quand la double authentification est active et qu’il reste au moins un code de secours inutilisé enregistré avant la migration `0018`, donc sans sel), `storage_quota_bytes` étant le quota effectif (personnel, sinon celui de l’instance, sinon `null`).
- `POST /auth/password` avec `{ "current_password", "new_password" }` : vérifie l’ancien mot de passe (403 s’il est faux), applique les règles d’inscription au nouveau (400), le hache en Argon2id, révoque toutes les autres sessions de l’utilisateur et renvoie `{ revoked_sessions }`. Les connexions gateway des sessions révoquées sont fermées aussitôt (opcode 9). 5 essais par 5 minutes.
- `DELETE /users/@me` avec `{ "password" }` : 403 pour un mot de passe faux, 400 tant que l’utilisateur possède une guilde (transfert ou suppression d’abord). Supprime les sessions, les relations d’amitié et de blocage, les appartenances aux guildes (avec leurs réglages de salon personnels et états de lecture), la participation aux groupes privés, les envois en attente et le fichier d’avatar ; vide le profil. Les messages restent, signés par le compte anonymisé (voir « Profils ») ; les conversations privées à deux restent lisibles par l’autre personne. Le nom d’utilisateur est libéré. Émet `USER_UPDATE` (profil anonyme) et `GUILD_MEMBER_REMOVE` vers chaque ancienne guilde, `USER_UPDATE` vers les anciens amis et correspondants, et ferme les connexions gateway du compte. Le serveur oublie aussitôt l’absence, le cache de statistiques, les interactions et messages éphémères en cours et les activités ouvertes du compte, qui ne sont donc pas réécrites dans l’historique à la fermeture du gateway ; un refus (400, 403) les laisse intacts.
- `POST /users/@me/avatar` : `multipart/form-data` avec un champ `file` (PNG, JPEG, GIF ou WebP reconnu par ses premiers octets, 8 Mio au plus : 400 ou 413 sinon). L’image est décodée, recadrée au carré central, réduite à 256 × 256 au plus et ré-encodée en PNG, sans métadonnées. Elle reçoit un nom neuf à chaque envoi ; l’ancienne est effacée. Renvoie l’utilisateur et émet `USER_UPDATE`. `DELETE /users/@me/avatar` retire l’avatar. 10 changements par 10 minutes.
- `GET /avatars/{name}` sert l’image sans authentification (`Content-Type: image/png`, `X-Content-Type-Options: nosniff`, CSP `default-src 'none'; img-src 'self'; sandbox`, cache public d’un an) ; 404 pour un nom inconnu ou mal formé.
- `GET /instance` (sans authentification) : `{ registration_mode, max_file_bytes }`, pour l’écran d’inscription.
- `GET /instance/privacy` (sans authentification, N-CONF-03) : `{ policy, updated_at, message_retention_days, attachment_retention_days, audit_log_retention_days, pending_upload_retention_hours }`. `policy` est le texte brut de la page « Confidentialité & Données » écrit par l’administrateur (vide tant qu’il n’a rien enregistré : l’interface affiche alors son texte par défaut), `updated_at` la date de son dernier enregistrement en secondes Unix (`null` avant le premier), et les trois durées de conservation sont celles de `GET /admin/settings` (`null` = illimitée). L’interface l’affiche comme du texte, jamais comme du HTML.

## Sessions

- `GET /auth/sessions` : sessions actives de l’appelant, de la plus récemment active à la plus ancienne : `[{ id, user_agent, device?, ip_addr, created_at, last_seen_at, expires_at, current }]` (`device` depuis J43, voir plus bas), dates en secondes Unix, `current` vrai pour la session qui fait la requête. `ip_addr` est approximative : réseau `/24` en IPv4 (`203.0.113.0/24`), `/48` en IPv6 ; c’est l’adresse réelle du client derrière un proxy de confiance (voir « Limites de débit »). `last_seen_at` est mis à jour au plus une fois par minute, par les requêtes REST authentifiées et par les vérifications du gateway.
- `DELETE /auth/sessions/{session_id}` : révoque une session de l’appelant (404 si elle n’existe pas, n’est pas à lui, est expirée ou déjà révoquée) et renvoie `{ revoked_sessions: 1 }`. Les connexions gateway de cette session reçoivent aussitôt `Invalid Session` et sont fermées ; les autres continuent. Révoquer la session courante équivaut à `POST /auth/logout`.
- `DELETE /auth/sessions` : révoque toutes les autres sessions de l’appelant, renvoie `{ revoked_sessions }` et ferme leurs connexions gateway.
- 30 révocations par minute.

## Double authentification

TOTP selon la RFC 6238 : HMAC-SHA1, 6 chiffres, pas de 30 secondes, une période d’écart tolérée de part et d’autre. Un code n’est accepté qu’une fois : le serveur retient la dernière période utilisée (`users.totp_last_step`) et refuse toute période égale ou antérieure.

- `POST /auth/totp/setup` avec `{ "password" }` : 403 pour un mot de passe faux, 400 si la double authentification est déjà active, 503 (J15) si le serveur n’a aucune clé pour chiffrer les secrets (ni `RCORD_TOTP_SECRET` ni `RCORD_VOICE_TOKEN_SECRET`). Tire un secret de 20 octets et renvoie `{ secret, uri }` : `secret` en base32 sans remplissage (32 caractères), `uri` au format `otpauth://totp/rcord:<nom>?secret=<secret>&issuer=rcord&algorithm=SHA1&digits=6&period=30` (nom encodé en pourcentage). Rappeler la route remplace le secret en attente. Rien n’est encore exigé à la connexion.
- `POST /auth/totp/enable` avec `{ "code" }` : 400 si `code` n’est pas fait de 6 chiffres, si aucun secret n’attend ou si la double authentification est déjà active ; 403 pour un code faux. Active la double authentification, tire 8 codes de secours à usage unique (16 caractères base32 en minuscules, groupés par 4 avec des tirets) dont seule une empreinte salée est gardée (depuis J15 : SHA-256 d’un sel aléatoire de 16 octets propre à chaque code suivi du code normalisé, colonne `salt` de la migration `0018` ; les codes antérieurs, sans sel, restent valables jusqu’à leur prochaine régénération et sont signalés par `backup_codes_outdated`), révoque toutes les autres sessions de l’utilisateur (connexions gateway fermées aussitôt) et renvoie `{ backup_codes, revoked_sessions }`. Les codes ne sont plus jamais affichés ensuite.
- `POST /auth/totp/disable` avec `{ "password", "code" }`, `code` étant un code TOTP ou un code de secours : 400 si la double authentification n’est pas active, 403 pour un mot de passe ou un code faux. Efface le secret et les codes de secours, renvoie `{ totp_enabled: false }`.
- `POST /auth/totp/backup-codes` avec `{ "password", "code" }` (J9), `code` étant un code TOTP de l’application et jamais un code de secours : 400 si la double authentification n’est pas active ou si `code` n’est pas fait de 6 chiffres, 403 pour un mot de passe faux ou un code faux ou déjà utilisé (la période est consommée comme à la connexion). Tire 8 nouveaux codes de secours, remplace en une transaction les empreintes des anciens (utilisés ou non), qui cessent aussitôt de fonctionner, et renvoie `{ backup_codes }`. Les sessions ouvertes restent ouvertes.
- Saisie des codes (J9) : le serveur retire les blancs (espaces, tabulations, espaces insécables) et les tirets (`-` et les tirets typographiques U+2010 à U+2014, U+2212) avant de valider un code TOTP ou un code de secours ; `123 456`, `123-456` et `ABCD EFGH IJKL MNOP` sont acceptés. Une saisie de plus de 64 caractères est refusée.
- `GET /users/@me/account` porte `totp_enabled`.
- Récupération sans e-mail : un code de secours, ou la réinitialisation du mot de passe par l’administrateur (`POST /admin/users/{user_id}/password`), qui désactive aussi la double authentification du compte.
- Le secret TOTP est chiffré au repos depuis J9 : `users.totp_secret` vaut `enc1:` suivi, en hexadécimal, d’un nonce aléatoire de 12 octets et du chiffré AES-256-GCM (étiquette de 16 octets comprise) ; l’identifiant de l’utilisateur (64 bits gros-boutiste) sert de données associées, si bien qu’un chiffré recopié sur un autre compte ne s’ouvre pas. La clé est dérivée par HKDF-SHA256 de `RCORD_TOTP_SECRET` si elle est réglée, sinon de `RCORD_VOICE_TOKEN_SECRET` ; un secret chiffré avec l’une des deux clés configurées reste lisible. Un secret en clair écrit par une version antérieure est accepté tel quel, puis chiffré au démarrage suivant du serveur (de même qu’un secret chiffré avec la clé de repli est rechiffré avec la clé principale). Depuis J15, sans aucun des deux secrets, aucun secret n’est plus écrit en clair : `POST /auth/totp/setup` répond 503 et le démarrage l’annonce en tête du journal ; si la base contient déjà un secret TOTP (en clair ou chiffré), le serveur refuse de démarrer tant qu’une clé n’est pas posée. Changer la valeur dont la clé principale est dérivée (`RCORD_TOTP_SECRET`, ou `RCORD_VOICE_TOKEN_SECRET` quand le premier est vide) sans garder l’ancienne dans l’autre variable rend les secrets existants illisibles : pour changer le secret vocal, copier d’abord son ancienne valeur dans `RCORD_TOTP_SECRET`. Les comptes dont le secret est illisible se connectent avec un code de secours ou après une réinitialisation par l’administrateur, et le démarrage les compte dans le journal. La suppression du compte efface le secret avec les codes de secours.
- 10 appels par 5 minutes pour chacune des quatre routes, par utilisateur, en plus du seau par adresse de `POST /auth/login`. Depuis J15, les codes faux de `disable` et `backup-codes` comptent aussi sur le compteur du second facteur du compte (voir « Jeton d’appareil »).

## Export des données

`GET /users/@me/export` renvoie l’archive JSON des données de l’appelant (`Content-Type: application/json`, `Content-Disposition: attachment; filename="rcord-export-<id>.json"`, `Cache-Control: no-store`) : `{ format: "rcord-export", version: 1, generated_at, profile, account, guilds, relationships, messages, dm_messages, attachments, sessions, settings }`, `settings` ayant la forme de `GET /users/@me/settings` (depuis J7, champ ajouté sans changer `version`).

- `profile` : l’utilisateur (forme de « Profils ») ; `account` : `{ created_at, is_instance_admin, totp_enabled, storage_used_bytes, storage_quota_bytes }`.
- `guilds` : `[{ id, name, owner, nick, joined_at }]` des serveurs dont il est membre ; `relationships` : `[{ user_id, username, kind }]` (`friend`, `pending_in`, `pending_out`, `blocked`).
- `messages` : messages de salon qu’il a écrits et non supprimés, `[{ id, guild_id, channel_id, channel_name, content, reply_to, edited, pinned, created_at }]` ; `dm_messages` : ses messages privés non supprimés, `[{ id, dm_id, content, reply_to, edited, pinned, created_at }]`. Les messages des autres n’y figurent pas.
- `attachments` : ses envois, `[{ id, message_id, dm_message_id, filename, content_type, size_bytes, created_at }]` (métadonnées seulement, les fichiers se téléchargent par leurs liens) ; `sessions` : comme `GET /auth/sessions`.
- Depuis J22 : `close_friends: [{ user_id, username, created_at }]`, la liste des amis proches de l’appelant (sans changer `version`).
- Depuis J66a : `authorized_applications: [{ application_id, name, scopes, created_at, updated_at, last_used_at? }]`, sans jeton ni code.
- Jamais exportés : l’empreinte du mot de passe, le secret TOTP, les empreintes des codes de secours et des jetons.
- 5 exports par 10 minutes.
- Depuis la finalisation de J15, l’archive est écrite en flux (`Transfer-Encoding: chunked`, sans `Content-Length`) et en JSON compact : les messages, messages privés et envois sont lus par pages de 500 et envoyés par morceaux de 64 Kio, un client lent freinant la lecture. Une erreur en cours d’écriture coupe la réponse : l’archive reçue est alors du JSON incomplet, jamais une archive valide tronquée.

## Préférences

Préférences d’interface et réglages de notifications de l’utilisateur (migration `0013`), partagés par toutes ses sessions.

- `GET /users/@me/settings` : `{ ui, notifications }`.
  - `ui` : `{ theme, font_scale, ptt_enabled, ptt_key, ptt_release_ms, vad_threshold, updated_at }`. `theme` vaut `dark` ou `light` ; `font_scale` 90, 100, 110 ou 125 (pour cent) ; `ptt_enabled` choisit « Appuyer pour parler » au lieu de la détection d’activité vocale ; `ptt_key` est un `KeyboardEvent.code` (1 à 32 lettres ou chiffres, par exemple `Backquote`, `KeyV`, `ControlLeft`, `F13`) ; `ptt_release_ms` est le délai de relâchement, de 0 à 500 ms ; `vad_threshold` est le seuil de détection de parole, de 0 à 1 ; `updated_at` est la date du dernier enregistrement en secondes Unix, `null` tant que l’utilisateur n’a rien enregistré.
  - Sans enregistrement, les valeurs par défaut reproduisent le comportement d’avant J7 : `{ theme: "dark", font_scale: 100, ptt_enabled: false, ptt_key: "Backquote", ptt_release_ms: 200, vad_threshold: 0.02, updated_at: null }` et `notifications: []`.
  - `notifications` : `[{ scope, scope_id, level, muted_until, suppress_everyone }]`, triés `global`, puis `guild`, puis `channel`, puis par identifiant. `scope` vaut `global` (`scope_id` nul), `guild`, `channel` ou, depuis J40, `dm` (`scope_id` : identifiant du serveur, du salon ou de la conversation privée, en chaîne). `level` vaut `all` (tout message), `mentions` (mentions de l’utilisateur, de ses rôles, et `@everyone`/`@here`) ou `nothing`. `muted_until` est la fin d’une mise en sourdine temporaire en secondes Unix (`null` : pas de sourdine ; une date passée ne coupe plus rien). `suppress_everyone` retire `@everyone` et `@here` des mentions qui notifient. Ne figurent que les réglages des serveurs dont l’utilisateur est membre et des salons qui existent dans ces serveurs : un réglage reste en base quand on quitte un serveur et réapparaît si l’on y revient.
- `PATCH /users/@me/settings` avec `{ "ui"?: {…}, "notifications"?: [ … ], "reset"?: [{ "scope", "scope_id"? }] }`, tout facultatif :
  - `ui` : champs partiels, fusionnés avec les préférences enregistrées ; `updated_at` est posé par le serveur ;
  - `notifications` : réglages complets, chacun créé ou remplacé pour sa portée ;
  - `reset` : portées dont le réglage est supprimé, pour revenir à l’héritage.
  - Erreurs : 400 pour une taille de texte, une touche, un délai ou un seuil hors bornes, un `scope_id` présent sur `global` ou absent ailleurs, une portée répétée dans la même requête, un salon de catégorie, `muted_until` négatif ou au-delà de l’an 3000, plus de 100 réglages ou 100 remises à zéro par requête, ou plus de 500 réglages enregistrés au total ; 404 pour un serveur dont l’appelant n’est pas membre ou un salon inconnu ; 403 pour un salon sans `VIEW_CHANNEL` ; 422 pour un thème, un niveau ou une portée inconnus, ou un nombre mal typé. Une requête refusée n’écrit rien.
  - Réponse : l’état complet, comme `GET`. Émet `USER_SETTINGS_UPDATE` (même charge) vers toutes les connexions gateway de l’utilisateur, et à lui seul. 30 modifications par minute.
- `READY` porte les mêmes réglages (`settings`) et le statut de présence de l’utilisateur (`user.status`), pour que le client les applique dès sa connexion.
- Les notifications sont produites par le client : le serveur n’envoie pas de notification système. Règle appliquée par l’interface web, dans l’ordre :
  1. statut `dnd` (« Ne pas déranger ») : ni son ni notification système, quel que soit le réglage (les badges de non-lus et de mentions restent), sauf, depuis J22, les messages privés, mentions directes et appels d’un ami proche quand `ui.dnd_allow_close_friends` est vrai (voir « Amis proches et effets sonores (J22) ») ;
  2. sourdine : un `muted_until` futur sur le salon, sur son serveur ou en global coupe le son et la notification système ;
  3. niveau : celui du salon s’il a un réglage, sinon celui du serveur, sinon le réglage global, sinon `mentions` ; `suppress_everyone` est pris au même endroit, `false` par défaut ;
  4. message privé : notifié sauf statut `dnd`, sourdine globale ou niveau global `nothing`.
- La suppression du compte efface préférences et réglages ; l’export les inclut.

En ligne de commande : `rcord-cli account settings <jeton> [--theme dark|light] [--font-scale N] [--ptt true|false] [--ptt-key CODE] [--ptt-release-ms N] [--vad-threshold X] [--notify PORTÉE=NIVEAU[,mute=SECONDES][,suppress-everyone]]… [--reset PORTÉE]…`, `PORTÉE` valant `global`, `guild:<id>` ou `channel:<id>` ; sans option, la commande affiche les réglages ; la sortie est le JSON de la réponse.

## Administration de l’instance

Un administrateur d’instance a `users.is_instance_admin = 1`. Depuis J34, il ne se nomme que sur l’hôte : `rcord-cli admin promote <nom> --yes` (voir « Maintenance » et `SECURITY.md`) ; `RCORD_INITIAL_ADMIN` est ignorée et aucune route HTTP ne change ce drapeau. Toutes les routes `/admin/…` répondent 403 à un autre utilisateur, 403 `40059` à un administrateur absent de `RCORD_ADMIN_ALLOWLIST` et 403 `40057` (`ADMIN_2FA_REQUIRED`) à un administrateur sans double authentification. `READY.user.is_instance_admin` indique le statut au client.

- `GET /admin/overview` : `{ users, disabled_users, deleted_users, admins, guilds, channels, messages, attachments, attachment_bytes, database_bytes, files_on_disk_bytes, memory_rss_bytes, uptime_secs, online_users, voice_sessions, open_reports, registration_mode, version }`. `database_bytes` vient de `PRAGMA page_count` × `page_size` ; `files_on_disk_bytes` additionne les fichiers des dossiers de pièces jointes et d’avatars ; `memory_rss_bytes` est lu dans `/proc/self/status` (`null` hors Linux).
- `GET /admin/settings` et `PATCH /admin/settings` : `{ registration_mode, default_storage_quota_bytes, max_file_bytes, max_guilds_per_user, pending_upload_retention_hours, message_retention_days, attachment_retention_days, audit_log_retention_days, instance_storage_quota_bytes, link_previews_enabled }` (`link_previews_enabled`, J18 : booléen, `true` par défaut et absent de la base tant qu’il n’a pas été enregistré ; à `false`, le serveur ne va plus chercher aucun aperçu et n’en joint plus aux messages qu’il renvoie, ceux du cache compris ; `instance_storage_quota_bytes`, J15 : plafond en octets de toutes les pièces jointes de l’instance, positif ou `null` pour illimité, absent de la base par défaut). Le `PATCH` est partiel (au moins un champ, 400 sinon) ; `null` efface un quota ou une limite. Bornes : `registration_mode` parmi `open`, `invite_only`, `closed` (422 sinon) ; `max_file_bytes` de 1024 à 104857600 ; quota par défaut positif ; `max_guilds_per_user` de 0 à 10000 ; `pending_upload_retention_hours` de 1 à 720 ; chacune des trois durées de conservation (N-CONF-02) de 1 à 3650 jours, ou `null` pour une conservation illimitée. Valeurs de départ (migration `0011`) : `open`, 10 Mio, pas de quota, pas de limite de serveurs, 24 heures ; les trois durées de conservation sont absentes de la base, donc illimitées, tant que l’administrateur ne les règle pas : une instance mise à jour ne perd rien.
- `PUT /admin/privacy` avec `{ "policy": "texte" }` : enregistre le texte de la page de confidentialité (espaces de début et de fin retirés, 20 000 caractères au plus, 400 au-delà, texte vide accepté) et répond comme `GET /instance/privacy`. Limite : celle des autres routes d’administration.
- `GET /admin/invites`, `POST /admin/invites` avec `{ "max_uses"?: 1..10000, "ttl_secs"?: 1..7776000 }` et `DELETE /admin/invites/{code}` : codes d’inscription d’instance, `{ code, created_by, max_uses, uses, expires_at, created_at }` (code de 20 caractères hexadécimaux, dates en secondes Unix).
- `GET /admin/users?query=&limit=&offset=` : comptes (`query` cherche dans le nom et le nom affiché ; `limit` de 1 à 200, 50 par défaut), `{ user, is_instance_admin, is_disabled, deleted, storage_used_bytes, storage_quota_bytes, guilds_owned, active_sessions, created_at }`.
- `PATCH /admin/users/{user_id}` avec `{ "is_disabled"?, "is_instance_admin"?, "storage_quota_bytes"? }` : 400 si l’administrateur se désactive ou se retire ses droits ; 404 pour un compte inconnu ou supprimé. Désactiver révoque toutes les sessions, ferme les connexions gateway et retire de la voix ; le compte ne peut plus se connecter (403) tant qu’il n’est pas réactivé.
- `POST /admin/users/{user_id}/revoke-sessions` et `POST /admin/users/{user_id}/password` avec `{ "new_password" }` (réinitialisation par l’administrateur) : révoquent toutes les sessions du compte et renvoient `{ revoked_sessions }`. La réinitialisation désactive aussi la double authentification du compte (secret et codes de secours effacés), pour qu’un utilisateur qui a perdu son appareil et ses codes puisse se reconnecter.
- `GET /admin/guilds` : `{ guild, owner, members, channels, messages }` par serveur ; `DELETE /admin/guilds/{guild_id}` supprime un serveur comme son propriétaire le ferait.
- 120 actions d’administration par minute ; sauvegarde et purge : 6 par minute.

## Maintenance

- `POST /admin/backup` : sauvegarde cohérente dans `<RCORD_DATA_DIR>/backups/rcord-<horodatage>/` : `rcord.db` (instantané par `VACUUM INTO`, pris en premier), `files.tar` (archive ustar des pièces jointes et des avatars, envois en cours exclus) et `manifest.json` (`created_at`, `schema_version`, `files`, `database_bytes`). Réponse `{ directory, database_bytes, files, archive_bytes, created_at }`. Exige une base sur fichier (500 sinon). Le dossier est choisi par le serveur, jamais par le client.
- `POST /admin/purge` : supprime les sessions expirées ou révoquées, les envois jamais rattachés plus vieux que `pending_upload_retention_hours`, les envois interrompus (`*_upload`) et les fichiers des dossiers de pièces jointes et d’avatars qu’aucune ligne ne référence, ces deux derniers seulement s’ils ont plus d’une heure. Depuis la passe de finition, elle applique aussi les durées de conservation réglées : `message_retention_days` supprime réellement les messages de salon et les messages privés plus vieux que la durée (avec leurs réactions, mentions, épingles et fichiers, et leur entrée dans l’index de recherche), `attachment_retention_days` supprime les fichiers rattachés plus vieux que la durée en laissant le message, `audit_log_retention_days` supprime les entrées du journal d’audit plus vieilles que la durée. Les suppressions se font par lots de 500 lignes, et les fichiers devenus sans référence sont retirés du disque par la même purge. Depuis J9, les messages expirés encore visibles sont annoncés en direct par `MESSAGE_DELETE_BULK`, au plus 500 identifiants par événement : par salon aux membres qui le voient, par message privé à ses destinataires (charge `{ ids, dm_id }`) ; `rcord-cli admin purge`, qui ouvre la base sans passer par le serveur, n’annonce rien. Réponse `{ expired_sessions, orphan_uploads, stray_files, expired_messages, expired_attachments, expired_audit_entries }`. La même purge tourne toutes les 30 minutes dans le serveur, suivie depuis J9 de `PRAGMA shrink_memory` sur chaque connexion libre du pool SQLite. `rcord-cli admin purge` affiche les six compteurs sur une ligne : `expired_sessions=… orphan_uploads=… stray_files=… expired_messages=… expired_attachments=… expired_audit_entries=…`.
- En ligne de commande, avec les mêmes variables d’environnement que le serveur (`DATABASE_URL`, `RCORD_DATA_DIR`, `RCORD_ATTACHMENT_DIR`) : `rcord-cli admin promote <nom>`, `rcord-cli admin demote <nom>`, `rcord-cli admin backup`, `rcord-cli admin purge`, et `rcord-cli admin restore <dossier> --yes`, qui remplace le fichier de base (après avoir retiré ses fichiers `-wal` et `-shm`) et réécrit les fichiers de l’archive ; à lancer serveur arrêté. Une sauvegarde d’un schéma plus récent que l’exécutable est refusée. Planification : par `cron` ou un minuteur systemd qui lance `rcord-cli admin backup`.
- Au démarrage, quand des migrations restent à appliquer à une base sur fichier qui en a déjà, `rcord-server` en fait d’abord une copie par `VACUUM INTO` dans `backups/pre-migration-<ancienne>-to-<nouvelle>-<horodatage>.db`, à côté du fichier de base.
- Depuis J7, `rcord-cli admin settings [--registration-mode open|invite-only|closed] [--max-file-bytes N] [--default-quota-bytes N|none] [--max-guilds-per-user N|none] [--upload-retention-hours N] [--message-retention-days N|none] [--attachment-retention-days N|none] [--audit-retention-days N|none] [--instance-quota-bytes N|none] [--link-previews true|false]` (les deux dernières options depuis J15 et J18) lit et modifie les réglages de l’instance en ouvrant directement la base, avec les bornes de `PATCH /admin/settings` ; sans option, il les affiche ; la sortie est le JSON des réglages.

## Ligne de commande

`rcord-cli` (variable `RCORD_URL` ou option `--url`, `http://127.0.0.1:8080` par défaut) couvre, en plus des commandes de messagerie et de `listen` :

- modération par l’API, avec les droits du jeton donné : `mod kick <jeton> <serveur> <utilisateur> [--reason]`, `mod ban <jeton> <serveur> <utilisateur> [--delete-message-seconds N] [--reason]`, `mod unban`, `mod bans <jeton> <serveur>`, `mod timeout <jeton> <serveur> <utilisateur> <secondes> [--reason]` (0 lève l’exclusion), `mod audit-log <jeton> <serveur> [--action TYPE] [--limit N]` ;
- compte par l’API : `account show`, `account password <jeton> <actuel> <nouveau>`, `account delete <jeton> <mot de passe>`, `account sessions`, `account revoke <jeton> <session>` ou `--others`, `account export <jeton> [--output fichier]`, `account settings` (voir « Préférences ») ;
- exploitation par la base (voir « Maintenance ») : `admin promote`, `admin demote`, `admin settings`, `admin backup`, `admin restore`, `admin purge`.

Une réponse d’erreur de l’API est affichée avec son statut HTTP et son message.

## Métriques

`GET /metrics` (hors préfixe) renvoie les compteurs au format texte de Prometheus avec `Cache-Control: no-store`. Depuis J15, un jeton est toujours exigé, boucle locale comprise (J9 l’ouvrait sans jeton à la boucle locale, donc à tout client passé par un redirecteur local qui n’ajoute pas `X-Forwarded-For`, comme `ssh -L` ou la redirection de ports de VS Code) :

- `Authorization: Bearer <jeton>` avec la valeur de `RCORD_METRICS_TOKEN` (32 à 512 caractères ASCII imprimables, comparée en temps constant ; `install-pi.sh` la tire au hasard) ou le jeton de session d’un administrateur de l’instance ;
- sans jeton, ou avec un jeton inconnu : 401 avec `WWW-Authenticate: Bearer realm="metrics"` ; jeton de session d’un compte qui n’administre pas l’instance : 403.

Le `Caddyfile` fourni répond de toute façon 404 sur `/metrics` : Prometheus interroge le serveur sur `127.0.0.1:8080` avec `bearer_token`.

## Interface installable

Quand `RCORD_UI_DIR` désigne un `dist/` construit, `rcord-server` sert aussi, avec la CSP de l’interface (qui autorise `manifest-src` et `worker-src` sur sa propre origine) : `/manifest.webmanifest` (`application/manifest+json`, `Cache-Control: no-cache`), `/sw.js` (`text/javascript; charset=utf-8`, `no-cache`), `/favicon.ico` (`image/x-icon`) et `/favicon.svg` (`image/svg+xml`), ces deux derniers avec `Cache-Control: public, max-age=86400`. Un de ces fichiers absent répond 404 au lieu de la page de l’application. Les icônes de `/icons/` passent par le service de fichiers ordinaire.

Depuis J17, `GET /invite/{code}` sert la page de l’interface (`index.html`, même CSP, `Cache-Control: no-cache`, balise `rcord-api`) avec quatre balises Open Graph ajoutées dans `<head>` : `og:type`, `og:site_name`, `og:title` (« Rejoindre <nom de la guilde> sur rcord ») et `og:description` (« N membres · M en ligne ») pour une invitation utilisable, « Invitation rcord » et « Cette invitation est invalide ou a expiré. » sinon. Le nom de la guilde y est échappé (`&`, `<`, `>`, `"`, `'`, caractères de contrôle). La lecture de l’invitation prend un jeton dans le seau « aperçu d’une invitation » de l’adresse ; quand il est vide, la page est servie quand même, sans balise Open Graph ni requête en base, et jamais en 429. Les autres chemins sous `/invite` (`/invite`, `/invite/`, `/invite/a/b`, `/invite/<code>/`) reçoivent la page ordinaire de l’interface, sans balise. Sans `RCORD_UI_DIR`, ces chemins répondent 404. Le `Caddyfile` fourni réécrit `/invite/*` vers `index.html` (page statique, donc sans balise Open Graph dynamique).

## Recherche

`GET /guilds/{id}/search?q=&channel_id=&sort=&limit=&offset=` interroge l’index FTS5 `messages_fts`, tenu à jour par des déclencheurs SQL. `q` fait 1 à 256 caractères ; chaque mot est recherché comme préfixe, sans tenir compte de la casse ni des accents, et tous les mots doivent être présents. Les opérateurs de FTS5 saisis par l’utilisateur sont neutralisés. `sort` vaut `relevance` (BM25, par défaut) ou `date` ; `limit` va de 1 à 50 (25 par défaut), `offset` jusqu’à 5000. Seuls les salons où l’appelant a `VIEW_CHANNEL` sont parcourus ; `channel_id` restreint à un salon (404 s’il n’est pas visible). Réponse : `{ total, offset, limit, hits: [{ message, score }] }`, chaque `message` étant complet (pièces jointes, mentions, réactions). Pour ouvrir un résultat dans son contexte : `GET /channels/{channel_id}/messages?around={id}`.

Les messages privés ont leur propre recherche, `GET /dms/search` (J13), décrite dans « Messages privés ».

Depuis J20, les deux recherches acceptent `author_id`, `before`, `after` et `has`, et `q` devient facultatif dès qu’un filtre est donné : voir « Filtres de recherche » dans la section J20.

## Limites de débit

### Suppressions en rafale

`DELETE /channels/{id}` (catégorie comprise), `DELETE /guilds/{id}/roles/{role_id}` et `DELETE /webhooks/{id}` partagent un compte par personne et par serveur : 20 suppressions d’affilée, puis une toutes les 2 secondes. Elle vaut pour tout le monde, propriétaire et robots compris. Seule une suppression réussie compte ; ce que le serveur efface de lui-même (salon vocal temporaire vide, rôle d’un robot retiré) ne compte pas. Au-delà : 429 `40192`, `{ code, message, retry_after }` et l’en-tête `Retry-After` en secondes, et rien n’est supprimé. Le refus vient après la vérification des droits : il ne dit rien d’un salon que la personne ne voit pas. Supprimer une catégorie compte pour une suppression et garde ses salons. Les SDK attendent la durée annoncée puis recommencent, sans bloquer leurs autres demandes. Le compte vit en mémoire et repart de zéro au redémarrage du serveur.

### Requêtes

Toutes les routes sauf `/health` passent d’abord par un seau à jetons par adresse IP : rafale de 120 requêtes, recharge de 20 par seconde, HTTP 429 avec `Retry-After` au-delà.

L’adresse retenue est celle du pair TCP (depuis la finalisation de J15, une adresse IPv6 publique, de `2000::/3`, compte pour tout son /64, qu’un seul abonné obtient d’ordinaire en entier ; une adresse privée, comme celles de Tailscale qui partagent toutes un même /64, garde sa propre clé), sauf si ce pair est un proxy de confiance qui présente le secret du proxy (voir « Transport ») : la boucle locale (`127.0.0.1`, `::1`) ou une entrée de `RCORD_TRUSTED_PROXIES` (adresses ou plages CIDR séparées par des virgules, 64 au plus, par exemple `172.31.250.1,10.0.0.0/8`). Dans ce cas seulement, `X-Forwarded-For` (tous les en-têtes, dans l’ordre) est lu de droite à gauche en sautant les proxys de confiance : la première adresse qui n’en est pas un est le client ; une entrée illisible arrête la lecture (la dernière adresse lue est alors retenue) ; 16 sauts au plus. Un `X-Forwarded-For` envoyé directement par un client qui n’est pas un proxy de confiance est ignoré.

Cinq groupes de routes ont en plus leur propre seau par adresse :

| Routes | Rafale | Recharge |
| --- | --- | --- |
| `POST /auth/login`, `POST /auth/totp/*` | 30 | 1 toutes les 10 secondes |
| `POST /auth/register` | 20 | 20 par heure |
| `POST /channels/{id}/messages`, `POST /dms/{id}/messages` | 120 | 10 par seconde |
| `POST /uploads`, `POST /uploads/sessions` (J59a), `POST /users/@me/avatar` | 60 | 1 toutes les 5 secondes |
| `GET` et `HEAD /invites/{code}` (aperçu public, J17), lecture de l’invitation par la page `/invite/{code}` | 40 | 1 toutes les 2 secondes |

Le seau des aperçus d’invitation est commun à la route de l’API et à la page `/invite/{code}` servie par `RCORD_UI_DIR`. La page elle-même n’est jamais refusée : seau vide, elle est servie sans lire l’invitation (voir « Interface installable »), et, comme les autres fichiers de l’interface, elle ne passe pas par le seau général.

Les seaux par adresse et les compteurs du tableau suivant vivent en mémoire du processus, repartent de zéro au redémarrage et sont bornés à 10 000 clés chacun : quand une table est pleine, les entrées les moins sollicitées sont évincées pour faire place aux nouvelles, et les clés déjà bloquées restent bloquées. Les garder en base coûterait une écriture SQLite par requête, sur la carte SD du Pi ; un redémarrage ne se provoque pas de l’extérieur. Depuis J15, les compteurs d’authentification, eux, sont en base et survivent au redémarrage (voir « Jeton d’appareil ») : échecs de connexion par compte pour les appareils inconnus et par appareil connu (10 par 5 minutes), échecs du second facteur par compte (10 par 15 minutes), et plafond des inscriptions ouvertes (30 par heure pour l’instance).

Les actions ci-dessous ont en plus un compteur par fenêtre fixe, en mémoire :

| Action | Limite | Clé |
| --- | --- | --- |
| `POST /auth/totp/setup`, `/enable`, `/disable` | 10 par 5 minutes, compteur par route | utilisateur |
| `DELETE /auth/sessions`, `DELETE /auth/sessions/{id}` | 30 par minute, compteur commun | utilisateur |
| `GET /users/@me/export` | 5 par 10 minutes | utilisateur |
| `PATCH /users/@me/settings` | 30 par minute, compté après la validation | utilisateur |
| `POST /voice/join` | 20 par minute | utilisateur |
| `POST /dms/{id}/call/ring` | 10 par minute | utilisateur |
| `POST /dms/{id}/call/decline` | 30 par minute | utilisateur |
| `POST /voice/sfu` | 60 par minute | utilisateur |
| `GET /voice/sfu/stats` | 45 par minute (J61a) | utilisateur |
| `PATCH /voice/state` | 30 par minute pour les drapeaux vidéo, 120 par minute pour `whisper_targets` (J24) | utilisateur |
| `POST /voice/agreements` | 120 par minute (J61b) | utilisateur |
| `POST /voice/token` | 6 par minute | utilisateur |
| `POST /voice/soundboard` | 8 par 20 secondes | utilisateur |
| `POST /voice/stream-request` | 6 par minute, et 1 par minute pour un même destinataire (J43) | utilisateur |
| `POST /guilds/{id}/sounds`, `DELETE /guilds/{id}/sounds/{sound_id}` | 10 par 10 minutes, compteur commun | utilisateur |
| `PATCH /guilds/{id}/voice-states/{user_id}` | 30 par minute | modérateur |
| `POST /channels/{id}/messages`, modification d’un message | 20 par 10 secondes | utilisateur |
| `POST /channels/{id}/typing`, `POST /dms/{id}/typing` | 10 par 10 secondes, compteur commun | utilisateur |
| `POST /channels/{id}/ack`, `POST /dms/{id}/ack`, `POST /guilds/{id}/ack` | 60 par 10 secondes, compteur commun | utilisateur |
| `POST /uploads` | 30 par 10 minutes | utilisateur |
| `POST /uploads/sessions` (J59a) | 30 par 10 minutes | utilisateur |
| `PUT /uploads/sessions/{id}/chunks/{index}` (J59a) | 3 000 par 2 minutes | utilisateur |
| `POST /uploads/sessions/{id}/complete` (J59a) | 60 par 10 minutes | utilisateur |
| `POST /guilds/{id}/invites` | 20 par 10 minutes | utilisateur |
| `DELETE /guilds/{id}/invites/{code}` | 60 par minute | utilisateur |
| `POST /invites/{code}` | 20 par minute | utilisateur |
| modifier, transférer, supprimer, quitter une guilde | 30 par minute | utilisateur |
| `POST /dms/{id}/messages`, modification d’un message privé | compteur partagé avec les messages de salon | utilisateur |
| `POST /dms` | 30 par 10 minutes | utilisateur |
| `POST /friends` | 20 par 10 minutes | utilisateur |
| autres changements de relation | 60 par minute | utilisateur |
| `PATCH /users/me` | 10 par minute | utilisateur |
| réactions (ajout, retrait, liste), salons et messages privés | 40 par 10 secondes | utilisateur |
| épingles, salons et messages privés | 30 par minute | utilisateur |
| rôles, réglages de salon, création, modification, réordonnancement et suppression de salons | 60 par minute, compteur commun | utilisateur |
| `GET /guilds/{id}/search` et `GET /dms/search` (J13) | 30 par 10 secondes, compteur commun | utilisateur |
| les mêmes recherches (S5) | trois à la fois, une seule par personne ; la suivante attend 5 secondes au plus, puis 503 | instance |
| votes de sondage, salons et messages privés (J13) | 20 par 10 secondes | utilisateur |
| création et retrait de signets (J13) | 30 par minute, compteur commun | utilisateur |
| actions de modération (expulsion, bannissement, levée, exclusion, suppression en masse, statut d’un signalement) | 30 par minute, compteur commun | modérateur |
| `POST /guilds/{id}/reports` | 10 par 10 minutes | utilisateur |
| `POST /auth/password` | 5 par 5 minutes | utilisateur |
| `DELETE /users/@me` | 5 par 5 minutes | utilisateur |
| `POST` et `DELETE /users/@me/avatar` | 10 par 10 minutes | utilisateur |
| routes `/admin/…` qui modifient | 120 par minute | administrateur |
| `POST /admin/backup`, `POST /admin/purge` | 6 par minute, compteur commun | administrateur |

## En-têtes de sécurité et CORS

Toute réponse du serveur porte `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY` et, si la route n’en a pas posé une plus stricte (avatars et pièces jointes gardent leur `default-src 'none'; … sandbox`), `Content-Security-Policy: default-src 'self'; script-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'`. `Strict-Transport-Security: max-age=31536000` s’ajoute quand la requête arrive d’un proxy de confiance avec `X-Forwarded-Proto: https` et, depuis la finalisation de J15, le secret du proxy.

### Transport (J15)

- Le serveur n’écoute par défaut que sur `127.0.0.1:8080` (`RCORD_HTTP_BIND`). Il ne répond en HTTP clair qu’à un client de sa propre machine : une requête dont le pair TCP n’est pas la boucle locale, sauf si un proxy de confiance la transmet avec le secret du proxy et `X-Forwarded-Proto: https`, reçoit 403 `{ "code": 40030, "message": "this server only answers over HTTPS, or to clients on its own machine" }`, `/health` et le WebSocket compris. Caddy (même machine) ou, en variante Docker, la passerelle du pont transmettent `X-Forwarded-Proto: https` et le secret.
- Secret du proxy (finalisation de J15) : `X-Forwarded-For` et `X-Forwarded-Proto` ne sont lus que si la requête vient d’un proxy de confiance (boucle locale ou `RCORD_TRUSTED_PROXIES`) **et** porte `X-Rcord-Proxy-Secret` égal à `RCORD_PROXY_SECRET` (32 à 512 caractères ASCII imprimables, comparé en temps constant, jamais journalisé). Caddy le pose par `header_up`, qui remplace toute valeur envoyée par le client. Sans ce secret, un redirecteur TCP local (`ssh -L`, redirection de ports de VS Code, `socat`) ne permet plus au client de choisir son adresse : la requête est traitée comme un client direct de la boucle locale (une seule clé de débit pour tous les clients du redirecteur, adresse de session `127.0.0.0/24`, pas de HSTS). Sans `RCORD_PROXY_SECRET`, aucun en-tête transmis n’est lu et le serveur l’annonce au démarrage ; la première requête dont les en-têtes transmis sont ignorés est aussi signalée dans le journal.
- Variante Docker : la passerelle du pont (`172.31.250.1`) n’est pas la boucle locale. Un client en clair de l’hôte lui-même (`curl http://127.0.0.1:8080` sur l’hôte, Prometheus de l’hôte) arrive par elle sans le secret et reçoit 403 `40030` ; c’est voulu (aucune exception au HTTPS en dehors de `localhost` et `127.0.0.1` du même espace réseau). Pour un contrôle local, passer par Caddy en HTTPS, ou lancer la commande dans le conteneur (`docker compose exec server /opt/rcord/rcord-cli --url http://127.0.0.1:8080 …`).
- `RCORD_ALLOWED_ORIGINS` n’accepte plus que des origines `https://`, plus `http://localhost` et `http://127.0.0.1` (tout port) pour le développement : une autre origine `http://` empêche le serveur de démarrer.
- Les clients (interface, application de bureau, `rcord-cli`, `rcord-client-core`, `rcord-loadtest`) refusent toute adresse de serveur qui n’est pas en `https://`, sauf `http://localhost` et `http://127.0.0.1` ; le WebSocket se déduit de l’adresse (`https` → `wss`, `http` → `ws`).

CORS : seules les origines autorisées reçoivent `Access-Control-Allow-Origin` (écho de l’origine, sans `Access-Control-Allow-Credentials` : l’authentification passe par l’en-tête `Authorization`, jamais par un cookie). Méthodes `GET`, `POST`, `PUT`, `PATCH`, `DELETE` ; en-têtes `Authorization` et `Content-Type` ; `Content-Disposition` et `Retry-After` exposés ; pré-vérification gardée 10 minutes. `RCORD_ALLOWED_ORIGINS` liste les origines admises (`https://chat.example.org,https://pi.tailnet.ts.net`, 32 au plus, sans chemin, `https://` seulement hors `localhost` et `127.0.0.1` depuis J15) ; depuis J14, les trois origines de l’application de bureau (`tauri://localhost`, `http://tauri.localhost`, `https://tauri.localhost`, sans port) restent admises en plus de la liste, pour que l’application installée joigne une instance de production sans réglage. Vide, c’est la valeur de développement : toute origine `http` ou `https` sur `localhost` ou `127.0.0.1`, quel que soit le port, plus ces trois origines de bureau. Depuis la finalisation de J15, `[::1]` est traité comme par les clients : `http://[::1]` est refusé dans `RCORD_ALLOWED_ORIGINS` (le serveur ne démarre pas) et ne fait plus partie de la valeur de développement ; `https://[::1]` peut être listé. Une connexion TCP venue de `::1` reste un client local, `localhost` pouvant s’y résoudre. Une interface servie par la même origine que l’API (Caddy en production) n’a pas besoin d’y figurer. Le gateway WebSocket n’est pas concerné par CORS : son jeton passe dans `Identify`. Depuis J15, l’ouverture du gateway (`/gateway`) et du relais média (`/api/v1/voice/relay`) vérifie l’en-tête `Origin` quand il est présent : origine admise par la règle ci-dessus, ou origine dont l’hôte et le port sont ceux de l’en-tête `Host` (interface servie par la même adresse que l’API) ; sinon 403 avant toute ouverture. Les clients natifs, qui n’envoient pas d’`Origin`, ne sont pas concernés.

## Journaux

Chaque requête est journalisée avec sa méthode, son statut et son chemin masqué : le segment qui suit `invites` ou, depuis J17, `invite` devient `[REDACTED]` (`/api/v1/invites/[REDACTED]`, `/api/v1/invites/[REDACTED]/accept`, `/api/v1/guilds/{id}/invites/[REDACTED]`, `/api/v1/admin/invites/[REDACTED]`, `/invite/[REDACTED]`) et toute chaîne de requête est remplacée par `?[REDACTED]` (termes de recherche, signatures des liens de fichiers). Le span de traçage HTTP utilise le même chemin masqué. Aucun corps de requête n’est journalisé : ni mot de passe, ni jeton, ni contenu de message ; les adresses IP ne le sont pas non plus.

## Soundboard (J11)

Un son de serveur est `{ id, guild_id, name, emoji, uploader_id, content_type, duration_ms, volume, created_at }` (table `guild_sounds`, migration `0015`).

- `GET /guilds/{id}/sounds` (membre, 404 sinon) : les sons de la guilde, du plus ancien au plus récent.
- `POST /guilds/{id}/sounds` (`MANAGE_GUILD`, 403 sinon), `multipart/form-data` : `name` (1 à 32 caractères imprimables), `emoji` facultatif (16 caractères au plus), `volume` facultatif (0 à 1, 1 par défaut), `file`. Le fichier fait au plus 512 Kio (413 au-delà) ; `storage/media.rs` en déduit le type par ses premiers octets (WAV PCM ou flottant, OGG Opus ou Vorbis, MP3) et en mesure la durée (en-tête WAV, dernière position de page OGG moins le pré-saut Opus, somme des trames MP3) : 400 pour un autre format, un fichier illisible ou plus de 5 000 ms. 48 sons au plus par guilde (400). Fichier rangé dans `<RCORD_DATA_DIR>/sounds/<id>_<ogg|mp3|wav>`, sauvegardé et purgé avec les avatars, supprimé avec la guilde. Réponse 201 et entrée `sound_create` au journal d’audit.
- `DELETE /guilds/{id}/sounds/{sound_id}` : l’auteur du son ou un détenteur de `MANAGE_GUILD` (403 sinon) ; 404 pour un non-membre ou un son inconnu. Fichier supprimé, entrée `sound_delete`.
- `GET /guilds/{id}/sounds/{sound_id}/audio` (membre) : le fichier, avec son type, `nosniff`, `Content-Security-Policy: default-src 'none'; sandbox` et un cache privé d’un jour.

## Emojis personnalisés (J12)

Un emoji est `{ id, guild_id, name, creator_id, animated, created_at }` (table `custom_emojis`, migration `0016`). Sa forme canonique dans un message ou une réaction est `<:nom:id>`, ou `<a:nom:id>` pour un emoji animé.

- `GET /guilds/{id}/emojis` (membre, 404 sinon) : les emojis de la guilde, du plus ancien au plus récent.
- `POST /guilds/{id}/emojis` (`MANAGE_GUILD`, 403 sinon ; refusé pendant une exclusion temporaire), `multipart/form-data` : `name` (2 à 32 lettres ASCII, chiffres ou `_`, unique dans la guilde, sensible à la casse) et `file` (PNG, WebP ou GIF, 2 Mio au plus ; JPEG refusé). L’image est ramenée par `storage/media.rs` dans un carré de 128 × 128 sans déformation ; un GIF animé est redimensionné image par image (fusionnées sur la toile entière, délais et boucle conservés ; 2 000 images et 60 millions de pixels produits au plus, 400 au-delà), ou recopié sans ré-encodage s’il tient déjà dans le cadre. Fichiers dans `<RCORD_DATA_DIR>/emojis/` : `<id>_png` (image fixe, toujours, première image pour un GIF) et `<id>_gif` (animation), sauvegardés, restaurés et purgés avec les autres. 200 emojis au plus par guilde (400). Réponse 201, `GUILD_EMOJIS_UPDATE` à la guilde et entrée `emoji_create` au journal d’audit. 10 envois et suppressions par 10 minutes et par utilisateur.
- `DELETE /guilds/{id}/emojis/{emoji_id}` : l’auteur ou un détenteur de `MANAGE_GUILD` (403 sinon) ; 404 pour un non-membre ou un emoji d’une autre guilde. Fichiers supprimés, `GUILD_EMOJIS_UPDATE`, entrée `emoji_delete`. Supprimer la guilde supprime ses emojis et leurs fichiers.
- `GET /emojis/{id}.png` et `GET /emojis/{id}.gif`, sans authentification (une balise `<img>` d’un non-membre ou d’un destinataire de message privé doit pouvoir l’afficher) : l’image, `nosniff`, `Content-Security-Policy: default-src 'none'; img-src 'self'; sandbox` et `Cache-Control: public, max-age=31536000, immutable`. `.png` existe pour tout emoji, `.gif` seulement pour un emoji animé ; 404 pour un emoji supprimé.
- Usage partout : à l’envoi et à l’édition d’un message de salon ou privé, le serveur relit chaque jeton `<:nom:id>`. Un emoji d’une guilde dont l’auteur est membre est réécrit sous sa forme canonique (nom et drapeau animé tirés de la base, quel que soit le salon, le serveur ou la conversation privée) ; un emoji inconnu, supprimé ou d’une guilde dont l’auteur n’est pas membre devient le texte `:nom:`. La limite de 4 000 caractères porte sur le texte ainsi réécrit.
- Réactions (salons et messages privés) : le segment `{emoji}` accepte, encodé dans l’URL, un emoji Unicode (32 octets au plus, comme avant) ou un emoji personnalisé (`<:nom:id>`, `<a:nom:id>`, `nom:id` ou `a:nom:id`). Ajouter une réaction personnalisée exige d’être membre de la guilde de l’emoji (400 sinon) ; la réaction est enregistrée sous la forme canonique, que renvoient les compteurs et les événements. Retirer une réaction ou lister ses auteurs ne vérifie que la forme (404 si elle est invalide).

## Images de profil et de serveur (J12)

- `POST /users/@me/banner` (`multipart/form-data`, champ `file`, PNG, JPEG, WebP ou GIF, 10 Mio au plus, 413 au-delà) : bannière ramenée dans 960 × 540 sans déformation ; `DELETE` la retire. Renvoient le profil et émettent `USER_UPDATE`.
- `POST /users/@me/avatar` accepte désormais un GIF animé (8 Mio au plus, recadré au carré de 256 px, animation conservée).
- `POST`/`DELETE /guilds/{id}/icon` (8 Mio, carré de 256 px) et `/guilds/{id}/banner` (10 Mio, 960 × 540) : `MANAGE_GUILD` (403), renvoient la guilde, émettent `GUILD_UPDATE` et écrivent `guild_update` au journal d’audit (`changes` : `icon_url` ou `banner_url`, ancien et nouveau chemin). `Guild` gagne `banner_url`.
- Toutes ces images sont servies par `GET /avatars/{nom}` (public, cache d’un an). Le nom dit le format : `<propriétaire>_<jeton>` est un PNG, `<propriétaire>_<jeton>_jpg` un JPEG (bannière opaque), `a_<propriétaire>_<jeton>` l’image fixe PNG d’une animation, dont le GIF est à `a_<propriétaire>_<jeton>_gif`. Le profil et la guilde ne donnent que le chemin de l’image fixe ; le client ajoute `_gif` à un nom qui commence par `a_` pour l’animer (au survol, quand le membre parle, dans la carte de profil). L’ancienne image est supprimée au remplacement ; la purge garde les fichiers cités par `users.avatar_path`, `users.banner_path`, `guilds.icon_path`, `guilds.banner_path` et `guild_members.guild_avatar_path`, animations comprises.
- `PATCH /users/me` et `PATCH /guilds/{id}` acceptent toujours des URL `http`/`https` saisies ; l’interface n’envoie plus que des fichiers.

## Profils par serveur (J12)

Un profil de serveur est `{ guild_id, user_id, nick, avatar_url, bio, accent_color }` (colonnes `nickname`, `guild_avatar_path`, `guild_bio`, `accent_color` de `guild_members`, migration `0016`) ; un champ `null` laisse place au profil global.

- `GET /guilds/{id}/member-profiles` (membre, 404 sinon) : les profils non vides de la guilde.
- `GET /guilds/{id}/members/@me` : son propre profil de serveur (404 pour un non-membre).
- `PATCH /guilds/{id}/members/@me` avec `{ "nick", "bio", "accent_color" }` : seuls les champs présents changent, au moins un est requis (400) ; `null` ou une chaîne vide efface. `nick` : 32 caractères imprimables au plus, sur une ligne ; `bio` : 190 caractères, retours à la ligne admis ; `accent_color` : entier de 0 à 16 777 215 (`0xRRGGBB`). 10 modifications par minute. Émet `GUILD_MEMBER_PROFILE_UPDATE` à la guilde.
- `POST`/`DELETE /guilds/{id}/members/@me/avatar` : avatar propre au serveur (mêmes règles que l’avatar global, GIF animé compris), même événement. 10 envois par 10 minutes (compteur partagé avec l’icône et la bannière de serveur).
- L’export (`GET /users/@me/export`) ajoute à chaque serveur `bio`, `accent_color` et `avatar_url`.

## Limites « Nitro » gratuites et messages vocaux (J12)

- Messages : 4 000 caractères (déjà vrai depuis la première version) ; l’interface affiche un compteur à partir de 3 000.
- Fichiers : `max_file_bytes` de l’instance peut monter jusqu’à 500 Mio (`MAX_FILE_BYTES_CEILING`, 100 Mio avant J12) ; l’envoi est écrit sur disque au fil de la réception et le téléchargement servi par `ServeFile` (lecture par plages), sans tout charger en mémoire.
- Serveurs : la migration `0016` pose `max_guilds_per_user = 200` sur une instance qui n’en avait pas (une valeur choisie est gardée ; `null` reste « illimité ») ; la règle compte toujours les serveurs possédés, au moment de la création.
- Messages vocaux : `POST /uploads` accepte deux champs facultatifs, toujours ensemble (400 sinon) : `duration_ms` (1 à 1 200 000) et `waveform` (base64 standard de 1 à 256 octets, un octet de 0 à 255 par barre). Ils ne valent que pour un fichier reconnu comme audio (400 sinon). La pièce jointe les renvoie (`duration_ms`, `waveform`, colonnes de `attachments`) ; le lecteur s’en sert pour la courbe et la recherche, car la durée d’un WebM de `MediaRecorder` est souvent inconnue.
- Préférences : `ui.theme` admet aussi `midnight_obsidian`, `abyssal_cyan`, `crimson_eclipse` et `emerald_forest` ; `ui.accent_color` (entier `0xRRGGBB` ou `null`, 400 au-delà de 16 777 215) donne la couleur d’accentuation personnalisée. `rcord-cli account settings` accepte `--theme midnight-obsidian` … et `--accent-color '#RRGGBB'` ou `none`.
- Limites de débit : les envois d’images ci-dessus (bannière, icône, bannière et avatar de serveur, emojis) passent par le palier `upload` ; les `GET` publics de `/avatars/` et `/emojis/` ont leur propre seau par adresse (rafale de 600, 60 par seconde) au lieu du seau général de 120.

## Aperçus de liens (J18)

Un aperçu est `{ url, kind, provider, site_name, author_name, title, description, theme_color, video_id, thumbnail }` : `url` est l’adresse telle qu’elle figure dans le message (forme normalisée, fragment compris), `kind` vaut `link`, `video` ou `image`, `provider` vaut `youtube` ou `generic`, `theme_color` est `#rrggbb` ou `null`, `video_id` un identifiant YouTube de 11 caractères ou `null`, `thumbnail` vaut `null` ou `{ url, width, height }` avec une adresse relative signée `/api/v1/embeds/thumb/<nom>?sig=<32 hexadécimaux>`. Les champs de texte sont `null` quand la page ne les donne pas ; le titre est borné à 256 caractères, la description à 350, les noms à 100.

- **Liens retenus** : les trois premières adresses `https://` distinctes du contenu, lues comme l’interface les lit (ponctuation finale retirée, parenthèses équilibrées gardées). Sont ignorés : `http://`, une adresse collée à un mot, une adresse dans du code (`` ` `` ou bloc), sous un spoiler `||…||` ou entre chevrons `<https://…>`, une adresse à identifiants (`https://nom:secret@…`), une adresse de plus de 2 000 caractères et toute adresse dont l’hôte est `RCORD_PUBLIC_HOST`.
- **Quand** : à la création et à l’édition d’un message de salon ou privé. La réponse et `MESSAGE_CREATE` (ou `DM_MESSAGE_CREATE`) portent déjà les aperçus présents dans le cache ; pour les autres, le serveur répond aussitôt puis résout en tâche de fond (4 résolutions simultanées au plus pour toute l’instance, 64 messages en attente au plus, les suivants restant sans aperçu), enregistre le résultat et émet `MESSAGE_UPDATE` ou `DM_MESSAGE_UPDATE` avec `edited` inchangé et la liste `embeds` complète. La lecture de l’historique, la recherche, les épingles et les messages enregistrés joignent les aperçus du cache sans jamais rien aller chercher.
- **Cache** : table `link_previews` (migration `0020`), clé SHA-256 de l’adresse sans fragment ; toutes les formes d’une vidéo YouTube (`youtube.com/watch?v=`, `youtu.be/`, `/shorts/`, `/live/`, `/embed/`, `m.` et `music.`) partagent la clé `https://www.youtube.com/watch?v=<id>`. Un résultat vaut 24 heures ; un échec est gardé 10 minutes (ligne vide, ou ancien aperçu prolongé) ; au-delà, l’adresse est résolue de nouveau au prochain message qui la contient.
- **Garde contre les requêtes vers le réseau interne** : `https://` seulement, port 443 seulement, aucune adresse à identifiants ; le nom est résolu par le serveur et la connexion ne se fait que vers les adresses résolues, toutes refusées si l’une d’elles est de bouclage, privée (`10/8`, `172.16/12`, `192.168/16`), de lien local (`169.254/16`), partagée (`100.64/10`), multicast, réservée ou de documentation, ou, en IPv6, hors de `2000::/3` (donc `::1`, `fc00::/7`, `fe80::/10`, les adresses IPv4 mappées `::ffff:0:0/96`) ou dans `2001::/32`, `2001:db8::/32`, `2002::/16` ; une adresse IP écrite dans le lien, sous toutes ses formes (`2130706433`, `0x7f.0.0.1`, `127.1`), passe le même contrôle avant toute requête. Trois redirections au plus (301, 302, 303, 307, 308), chacune revérifiée de la même façon ; 4 secondes en tout pour la page et ses redirections, autant pour la miniature ; 512 Kio de HTML lus au plus, 64 Kio pour la réponse oEmbed, 4 Mio pour une image (refusée au-delà) ; aucun proxy du système, aucun cookie, aucun `Referer`, `User-Agent: Mozilla/5.0 (compatible; rcord-link-preview/1.0)`. Au plus 30 résolutions par minute et par auteur, 20 par minute et par hôte visé.
- **Extraction** : pour une page (`text/html` ou `application/xhtml+xml`), `og:title` (sinon `twitter:title`, sinon `<title>`), `og:description` (sinon `twitter:description`, sinon `description`), `og:site_name` (sinon le nom d’hôte sans `www.`), `og:image` (et `og:image:secure_url`, `og:image:url`, `twitter:image`), `og:video` (qui donne `kind: "video"`), `<meta name="theme-color">` (`#rgb` ou `#rrggbb`), `<meta name="author">` ; rien n’est lu après `<body>`, ni dans un script, un style ou un commentaire. Une adresse qui répond par une image donne `kind: "image"`. Pour YouTube, le serveur interroge `https://www.youtube.com/oembed?format=json&url=https://www.youtube.com/watch?v=<id>` : `title`, `author_name` (le nom de la chaîne), `site_name: "YouTube"`, `theme_color: "#ff0000"`, `video_id` validé par `^[A-Za-z0-9_-]{11}$`, miniature `https://i.ytimg.com/vi/<id>/hqdefault.jpg`.
- **Miniatures** : téléchargées par le serveur sous la même garde, reconnues à leur contenu (PNG, JPEG, WebP, GIF), ré-encodées sans métadonnées dans 800 × 450 au plus (JPEG, ou PNG s’il y a de la transparence) et rangées dans `<RCORD_DATA_DIR>/embed_thumbs` sous le nom `<32 premiers hexadécimaux de la clé>` (PNG) ou `…_jpg`. `GET /embeds/thumb/{nom}?sig=` les sert sans jeton de session : la signature est un HMAC-SHA-256 du nom par `RCORD_ATTACHMENT_URL_SECRET`, sans échéance ; un nom mal formé, une signature absente ou fausse et un fichier absent répondent le même 404. Réponse : type de l’image, `nosniff`, `Content-Security-Policy: default-src 'none'; img-src 'self'; sandbox`, `Cache-Control: private, max-age=86400` ; seau de débit des images publiques (rafale de 600, 60 par seconde). Le client n’a donc jamais à contacter le site d’origine pour afficher un aperçu.
- **Masquage** : `suppress_embeds` (voir « Messages ») vide `embeds` pour tout le monde et pose `embeds_suppressed`; un message masqué ne déclenche aucune résolution.
- **Purge** : la purge périodique (et `POST /admin/purge`, `rcord-cli admin purge`) supprime les aperçus dont la dernière résolution a plus de 7 jours, avec leur miniature, puis les fichiers de `embed_thumbs` qu’aucune ligne ne référence (au-delà d’une heure). Le rapport de purge gagne `expired_link_previews`. Un message plus ancien perd alors son aperçu jusqu’à ce que son lien soit publié de nouveau. `embed_thumbs` n’entre pas dans les sauvegardes (c’est un cache) ; `files_on_disk_bytes` de `GET /admin/overview` le compte.
- **Réglage** : `link_previews_enabled` (voir `PATCH /admin/settings`).

## Salons avancés et liens de messages (J19)

- **Sujet, mode lent, limite vocale** : champs `topic`, `slowmode_secs` et `user_limit` d’un salon (voir « Salons »), 429 `40031` avec `retry_after` à l’envoi (voir « Messages »), 403 `40032` à l’entrée d’un salon vocal plein (voir `POST /voice/join`). Migration `0021_channel_settings.sql`.
- **Héritage et synchronisation** : voir « Rôles et permissions de salon » (`POST /channels/{id}/sync-permissions`, événement `CHANNEL_PERMISSIONS_SYNC`).
- **Serveur marqué lu** : `POST /guilds/{id}/ack` (voir « États de lecture »).
- **Liens de messages** : un lien a la forme `<origine>/channels/<guild_id>/<channel_id>/<message_id>`, ou `<origine>/channels/@me/<dm_id>/<message_id>` pour un message privé ; les trois identifiants sont des entiers décimaux de 1 à 20 chiffres. Ce n’est pas une route de l’API : quand `RCORD_UI_DIR` est posé, le serveur répond à ces chemins par la page de l’interface (comme à tout chemin hors `/api/`, `/health`, `/metrics` et `/gateway`), et le `Caddyfile` fait de même par `try_files`. C’est l’interface qui lit le chemin au chargement, attend la session, ouvre le serveur et le salon (ou la conversation privée), charge `GET …/messages?around=<message_id>` et surligne le message, puis ramène l’adresse à `/`. Le serveur ne révèle donc rien à qui n’est pas connecté : un lien vers un salon inaccessible aboutit aux 403 et 404 ordinaires de l’API. Dans un message, un lien de cette forme vers l’origine du serveur est suivi dans l’application au lieu d’ouvrir un onglet.

## Groupes, confidentialité, filtres, profils, fils et événements (J20)

Migration `0022_j20_social_complete.sql`. Codes d’erreur nouveaux : `40033` (fil archivé).

### Groupes de messages privés

Une conversation porte désormais `owner_id` (le créateur d’un groupe, `null` pour une conversation à deux et pour un groupe créé avant J20) et `icon_url` (`null` ou `/api/v1/avatars/<nom>`). Un groupe compte 10 membres au plus, créateur compris.

- `PATCH /dms/{id}` avec `{ "name": "…" }` ou `{ "name": null }` : renomme le groupe ou lui retire son nom (1 à 100 caractères). Tout membre du groupe le peut. 400 pour une conversation à deux ou un corps sans `name`, 404 pour qui n’est pas destinataire.
- `POST /dms/{id}/icon` (multipart, champ `file`, PNG, JPEG, GIF ou WebP de 2 Mio au plus, ré-encodé en carré comme une icône de serveur) et `DELETE /dms/{id}/icon` : tout membre du groupe. L’ancienne image est supprimée du disque.
- `PUT /dms/{id}/recipients/{user_id}` : ajoute un ami de l’appelant. 403 si la cible n’est pas son ami, 404 si elle n’existe pas, 400 au-delà de 10 membres ou pour une conversation à deux ; rejouée, la requête répond 200 sans rien changer. Le nouveau membre part avec tout l’historique marqué lu.
- `DELETE /dms/{id}/recipients/{user_id}` : le créateur retire un membre (403 pour les autres) ; `DELETE /dms/{id}/recipients/@me` : quitter le groupe. Quand le créateur part, le groupe passe au membre restant de plus petit identifiant. Quand le dernier membre part, la conversation, ses messages et leurs fichiers sont supprimés.
- Chacune de ces routes (sauf le départ) répond par la conversation complète et émet `DM_UPDATE` vers tous les destinataires. Le membre retiré ou parti reçoit `DM_DELETE`.
- Appels en cours : un membre retiré est sorti de l’appel du groupe et reçoit `CALL_ENDED` (`reason: "left"`) ; les autres reçoivent `CALL_UPDATE`. Un membre ajouté pendant un appel reçoit `CALL_UPDATE` et peut le rejoindre ; il n’est pas sonné.

### Confidentialité sociale

`ui.dm_privacy` (`everyone`, `requests` par défaut depuis J63a, `guild_members`, `friends_only`) et `ui.friend_request_privacy` (`everyone` par défaut, `guild_members`, `none`) se lisent et s’écrivent par `GET` et `PATCH /users/@me/settings`.

- `POST /dms` vers une seule personne applique le réglage de la **cible** : `everyone` admet tout compte, `guild_members` un ami ou un membre d’un serveur commun (comportement d’avant J20), `requests` les mêmes personnes, mais un non-ami attend une acceptation (voir « Ignorer une personne et demandes de messages (J63a) »), `friends_only` un ami seulement ; sinon 403. Un blocage dans un sens ou dans l’autre reste un 403.
- `POST /friends` applique le réglage de la cible à une **nouvelle** demande : `guild_members` exige un serveur commun, `none` refuse tout (403). Accepter par ce moyen une demande déjà reçue n’est jamais refusé.
- La migration de J20 reproduit le comportement d’avant ; celle de J63a garde le réglage de chaque compte existant.

### Filtres de recherche

`GET /guilds/{id}/search` et `GET /dms/search` acceptent quatre paramètres facultatifs, combinables entre eux et avec `q` :

- `author_id` : messages de cet auteur ;
- `before`, `after` : borne stricte, donnée en identifiant de message, en secondes Unix (11 chiffres au plus) ou en millisecondes Unix ; une valeur inférieure à 10^14 est lue comme une date ;
- `has` : `file` (au moins une pièce jointe), `image` (une pièce jointe d’image), `link` (le contenu porte `http://` ou `https://`), `embed` (un lien `https://` dont les aperçus ne sont pas masqués, que l’aperçu ait abouti ou non).

`q` peut être vide ou absent dès qu’un filtre est donné : les résultats sont alors triés du plus récent au plus ancien et `score` vaut 0. Sans `q` ni filtre, 400. Une valeur de `has` inconnue ou un `author_id` non numérique répond 400.

### Notes privées et « en commun »

- `GET /users/{id}` ajoute `note` : la note que **l’appelant** a écrite sur cet utilisateur, `null` sinon. Personne d’autre ne la reçoit, pas même l’intéressé.
- `PUT /users/{id}/note` avec `{ "note": "…" }` : 256 caractères au plus, retours à la ligne admis ; vide ou `null` l’efface. Réponse `{ target_id, note }`. 404 si le profil n’est pas visible de l’appelant, 400 au-delà de 256 caractères ou de 1 000 notes par compte.
- `GET /users/{id}/mutuals` : `{ guilds: [{ id, name, icon_url }], friends: [profil] }`, serveurs et amis communs à l’appelant et à la cible (100 amis au plus). 404 si la cible n’est ni un ami ni un membre d’un serveur commun ; listes vides pour soi-même.
- L’export (`GET /users/@me/export`) gagne `notes: [{ target_id, username, note, updated_at }]`. La suppression d’un compte efface ses notes et celles écrites sur lui.

### Rôles mentionnables

Depuis J64b, un rôle porte aussi `style` (`solid`, absent dans ce cas, `gradient` ou `holographic`) et `color_secondary` (voir « Soutiens, styles de rôles et pages publiques »).

Un rôle porte `mentionable` (vrai par défaut, y compris pour les rôles d’avant J20) ; `POST` et `PATCH …/roles` l’acceptent. Quand il est faux, seul un membre qui a `MENTION_EVERYONE` dans le salon peut mentionner le rôle : pour les autres, `@Nom` reste du texte, `<@&id>` est laissé tel quel, `mention_roles` ne contient pas le rôle et personne n’est notifié. Le rôle « tout le monde » n’a pas ce réglage (400).

### Fils de discussion

Un fil est rattaché à un salon texte et à un message de départ ; ses messages vivent dans la table `messages` avec un `thread_id` et gardent le `channel_id` du salon, dont ils suivent les permissions, le mode lent et l’exclusion temporaire. Un fil est `{ id, guild_id, parent_channel_id, starter_message_id, creator_id, name, archived, message_count, last_message_id, created_at }`.

- `POST /channels/{id}/messages/{message_id}/threads` avec `{ "name": "…" }` (1 à 100 caractères) : `SEND_MESSAGES` requis. 400 si le message a déjà un fil, s’il appartient lui-même à un fil, si le salon n’est pas un salon texte ou au-delà de 1 000 fils par salon.
- `GET /channels/{id}/threads?archived=true|false` : les fils du salon (100 au plus), actifs d’abord, puis du plus récemment actif au plus ancien.
- `GET /threads/{id}` ; `PATCH /threads/{id}` avec `name` ou `archived` : le créateur du fil ou un membre qui a `MANAGE_CHANNELS` (403 sinon).
- `GET /threads/{id}/messages` (mêmes paramètres que l’historique d’un salon) et `POST /threads/{id}/messages` (même corps que l’envoi dans un salon). Écrire dans un fil archivé répond 400 avec le code `40033`. `reply_to` doit désigner un message du même fil.
- Un message de fil porte `thread_id`. Il n’apparaît pas dans `GET /channels/{id}/messages`, ne change ni le dernier message ni les compteurs de mentions du salon, et ne peut pas être épinglé (404). Il se modifie, se supprime et reçoit des réactions par les routes du salon. La recherche le renvoie, avec son `thread_id`.
- Le message de départ porte `thread` (le fil et son compte de réponses) dans l’historique, la recherche et les épingles.
- Événements : `THREAD_CREATE`, `THREAD_UPDATE` (aussi après chaque message envoyé ou supprimé dans le fil), `MESSAGE_CREATE` et `MESSAGE_DELETE` avec `thread_id`.

### Événements de serveur

Un événement est `{ id, guild_id, channel_id, creator_id, name, description, starts_at, ends_at, status, interested_count, interested }`, les dates en secondes Unix. `status` vaut `scheduled`, `active`, `completed` ou `canceled` ; le serveur le calcule à la lecture : un événement prévu devient `active` à `starts_at` et `completed` à `ends_at`, ou 24 heures après son début s’il n’a pas de fin.

- `GET /guilds/{id}/events` : événements prévus ou en cours (100 au plus), par date de début ; `interested` dit si l’appelant s’est déclaré intéressé, et `channel_id` vaut `null` quand l’appelant ne voit pas ce salon. Un événement tenu dans un salon 18+ n’est jamais donné à un compte protégé, ni par cette route, ni par la passerelle. Si ce salon est supprimé, ou si l’équipe retire le salon de l’événement, la règle reste ; elle cesse quand l’équipe donne à l’événement un salon qui n’est pas 18+.
- `POST /guilds/{id}/events` avec `name` (1 à 100 caractères), `description` (1 000 au plus), `channel_id` (salon vocal du serveur que l’appelant voit, facultatif), `starts_at` (dans le futur, cinq ans au plus), `ends_at` (facultatif, après le début) : `MANAGE_GUILD` requis.
- `PATCH /guilds/{id}/events/{event_id}` : mêmes champs, plus `status` qui ne va que de `scheduled` à `active` ou `canceled`, et de `active` à `completed` ; `starts_at` ne change plus une fois l’événement commencé ; un événement terminé ou annulé ne se modifie plus. `DELETE` le supprime. `MANAGE_GUILD` requis.
- `PUT` et `DELETE /guilds/{id}/events/{event_id}/interested` : tout membre ; réponse : l’événement.
- Événements gateway : `GUILD_EVENT_CREATE`, `GUILD_EVENT_UPDATE`, `GUILD_EVENT_DELETE`, `GUILD_EVENT_USER_ADD`, `GUILD_EVENT_USER_REMOVE`.
- Un membre qui quitte le serveur perd ses marques d’intérêt ; la purge périodique supprime les événements finis depuis plus de 30 jours ; la suppression d’un salon vocal laisse l’événement sans salon.

## Amis proches et effets sonores (J22)

Migration `0023_j22_close_friends.sql` : table `user_close_friends (user_id, friend_id, created_at)`, clé `(user_id, friend_id)`, et colonne `dnd_allow_close_friends` (1 par défaut) de `user_ui_preferences`.

- `GET /users/@me/close-friends` : tableau des identifiants (chaînes) des amis proches de l’appelant, du plus ancien ajout au plus récent.
- `PUT /users/@me/close-friends/{user_id}` : ajoute un ami **accepté** (amitié dans les deux sens). 404 si l’utilisateur n’existe pas ; 400 pour soi-même, pour un compte qui n’est pas un ami accepté (inconnu, demande en attente, bloqué) et au-delà de 50 amis proches (`CLOSE_FRIENDS_MAX`). Rejouée, la requête répond 200 sans rien changer. Réponse : la liste complète.
- `DELETE /users/@me/close-friends/{user_id}` : retire l’ami de la liste ; 404 si l’utilisateur n’existe pas, 200 sinon, même s’il n’était pas dans la liste. Réponse : la liste complète.
- 60 changements par minute et par compte (429 au-delà).
- Chaque changement réel émet `CLOSE_FRIENDS_UPDATE` (`{ close_friends: [ids] }`, la liste complète) vers toutes les connexions de l’utilisateur concerné, et à lui seul : la liste est privée, l’ami proche n’en sait rien.
- Cohérence : retirer un ami (`DELETE /friends/{id}`) ou bloquer (`PUT /friends/{id}/block`), dans un sens ou dans l’autre, retire chacun de la liste de l’autre dans la même transaction et émet `CLOSE_FRIENDS_UPDATE` aux deux comptes dont la liste a changé. La suppression d’un compte efface sa liste et le retire de celle des autres, qui reçoivent `CLOSE_FRIENDS_UPDATE`.
- `READY` porte `close_friends` ; l’export (`GET /users/@me/export`) porte `close_friends: [{ user_id, username, created_at }]`.
- `ui.dnd_allow_close_friends` (booléen, vrai par défaut, absent des préférences d’avant J22 ⇒ vrai) se lit et s’écrit par `GET` et `PATCH /users/@me/settings` ; une valeur non booléenne répond 422.
- Règle de notification de l’interface (le serveur n’envoie toujours aucune notification système) : en statut `dnd`, tout reste muet, sauf, quand `dnd_allow_close_friends` est vrai, un message privé (à deux ou de groupe : c’est l’auteur qui compte), une mention directe sur un serveur (`<@id>` de l’utilisateur, ni rôle ni `@everyone`) et un appel entrant dont l’auteur est un ami proche. Les sourdines, le niveau `nothing` et les interrupteurs locaux « Son » et « Notifications du bureau » s’appliquent toujours. Un tel message joue l’alerte `vip_alert` et affiche la notification système ; un tel appel joue `vip_alert`, puis la sonnerie, et affiche la notification d’appel.
- Effets sonores : synthétisés par Web Audio dans l’interface (`lib/soundfx.ts`), aucun fichier ni requête. Seize événements (`voice_join`, `voice_leave`, `peer_join`, `peer_leave`, `mute`, `unmute`, `deafen`, `undeafen`, `ptt_on`, `ptt_off`, `stream_start`, `stream_stop`, `call_outgoing`, `call_incoming`, `message_in`, `vip_alert`), trois profils (`crystal` par défaut, `soft`, `minimal`), un volume global de 0 à 100 % et un interrupteur par événement, gardés par appareil dans `localStorage` (`rcord.soundfx`), pas dans les réglages du compte.

## Messages silencieux, messages éphémères, rappels et boîte de réception (J23)

Migration `0024_j23_signature.sql` : colonnes `silent` (0 ou 1, 0 par défaut) et `expires_at` (secondes Unix, nulle par défaut) de `messages` et de `dm_messages`, avec un index partiel sur les messages qui expirent ; table `message_reminders (id, user_id, guild_id, channel_id, dm_id, message_id, note, remind_at, fired, created_at)` (exactement un de `channel_id` et `dm_id`, `guild_id` avec `channel_id`, note de 1 à 256 caractères, `fired` à 0 ou 1, clés étrangères en cascade vers l’utilisateur, la guilde, le salon et la conversation) ; index de `dm_message_mentions (user_id)`, `message_role_mentions (role_id, message_id)` et des messages `mention_everyone`.

### Messages silencieux

- `POST /channels/{id}/messages`, `POST /dms/{id}/messages` et `POST /threads/{id}/messages` acceptent `silent: bool` (faux par défaut). Un contenu qui commence par `@silent` suivi d’un blanc (ou réduit à `@silent` avec une pièce jointe), sans distinction de casse, vaut `silent: true` : le préfixe et les blancs qui le suivent sont retirés **avant** la résolution des mentions et des emojis. `@silently` ou `@silent` au milieu du texte ne comptent pas. Un message réduit au préfixe, sans pièce jointe, répond 400.
- `Message`, `DmMessage` et `MESSAGE_CREATE` portent `silent: true` (le champ est absent quand il est faux). Le serveur ne change rien d’autre : non-lus, compteurs de mentions et boîte de réception avancent comme pour un message ordinaire.
- Règle de l’interface : un message silencieux ne joue aucun son et n’affiche aucune notification système, même d’un ami proche en « Ne pas déranger » ; il porte un badge discret « Silencieux ».

### Messages éphémères

- Les mêmes routes de salon et de message privé acceptent `ttl_secs` : 300, 3600 ou 86400 (400 pour toute autre valeur). Le serveur enregistre `expires_at = maintenant + ttl_secs` (secondes Unix) et le renvoie dans `Message`, `DmMessage` et `MESSAGE_CREATE`. `ttl_secs` est refusé (400) dans un fil.
- Une boucle du serveur passe toutes les 15 s : chaque message dont `expires_at` est échu est supprimé en douceur (marqué supprimé, contenu vidé, retiré de l’index de recherche, épinglage, sondage, signets et rappels effacés, mentions non lues décomptées, fichiers détachés puis effacés du disque), par lots de 200, puis annoncé par `MESSAGE_DELETE_BULK` (`{ ids, channel_id, guild_id }` aux membres qui voient le salon, `{ ids, dm_id }` aux destinataires d’une conversation privée).
- Entre l’échéance et le passage de la boucle (15 s au plus), le message reste lisible par l’historique et la recherche.

### Rappels personnels

- `GET /users/@me/reminders` : tous les rappels de l’appelant, déclenchés ou non, par `remind_at` croissant. Chacun : `id`, `guild_id` et `channel_id` (salon) ou `dm_id` (conversation privée), `message_id`, `note` (facultative), `remind_at` et `created_at` (secondes Unix), `fired`, et `preview` (`{ author_id, excerpt }`, 200 caractères au plus) seulement si le message existe encore et que l’appelant voit toujours le salon ou appartient toujours à la conversation.
- `POST /users/@me/reminders` : `{ channel_id | dm_id, message_id, remind_at, note? }`. 400 si les deux ou aucun de `channel_id` et `dm_id` sont donnés, si `remind_at` n’est pas dans le futur ou dépasse 366 jours, si la note dépasse 256 caractères (une note vide ou faite de blancs est ignorée), pour un message de fil, et au-delà de 100 rappels **en attente** par compte. 404 pour un salon d’un serveur dont l’appelant n’est pas membre, une conversation dont il n’est pas membre ou un message qui n’y est pas ; 403 pour un membre privé de `VIEW_CHANNEL` (règle commune des routes de salon). Réponse : le rappel avec `preview`. Émet `REMINDER_CREATE` vers les connexions de l’appelant. `note` est un texte lisible par le serveur : une note sur un message d’une conversation secrète est refusée (400, code `40164`) ; le rappel sans note passe. Celles d’avant cette règle sont effacées au démarrage du serveur (`docs/guide-admin.md`, section 13).
- `DELETE /users/@me/reminders/{id}` : 404 pour un rappel d’un autre compte ou inconnu ; émet `REMINDER_DELETE` (`{ id, message_id }`).
- 30 créations ou suppressions par minute et par compte (429 au-delà).
- Une tâche du serveur vérifie toutes les 5 s les rappels échus (`remind_at <= maintenant`), les marque déclenchés dans une seule requête et émet `REMINDER_TRIGGERED` (le rappel, `fired: true`, **sans** `preview`) vers les connexions de leur propriétaire. Un rappel déclenché hors ligne reste visible au prochain `READY`.
- Supprimer le message (par son auteur, la modération, la suppression en masse, la conservation ou l’expiration) supprime ses rappels ; supprimer le salon, la guilde ou la conversation aussi. Les rappels déclenchés sont purgés 30 jours après leur échéance par la purge périodique. La suppression du compte efface ses rappels.
- Effet sonore : un dix-septième événement de `lib/soundfx.ts`, `reminder` (carillon doux, désactivable dans « Sons »), joue au déclenchement, sauf en « Ne pas déranger » ou pendant une sourdine globale ; la notification système « Rappel » ouvre le message.
- `READY` porte `reminders` (même forme que `GET`) ; l’export porte `reminders: [{ id, guild_id, channel_id, dm_id, message_id, note, remind_at, fired, created_at }]`.

### Boîte de réception

- `GET /users/@me/mentions?before=&limit=` (`limit` de 1 à 50, 25 par défaut ; 30 lectures par minute) : `{ mentions, next_before? }`, du plus récent au plus ancien. Chaque entrée : `reason` (`user` pour `<@id>` de l’appelant, `role` pour un rôle qu’il détient, `everyone`, `close_friend` pour un message privé d’un ami proche qui ne le mentionne pas), `close_friend` (vrai quand l’auteur est un ami proche), puis, comme un signet, `kind: "channel"` avec `guild_id` et `message`, ou `kind: "dm"` avec `message`. Seuls les messages d’autrui, non supprimés, hors fils, dans un salon que l’appelant voit encore ou une conversation dont il est encore membre. `next_before` donne le curseur de la page suivante ; une page peut compter moins de `limit` entrées quand des messages invisibles sont écartés : continuer tant que `next_before` est présent.
- L’onglet « Non-lus » de l’interface n’utilise aucune route nouvelle : états de lecture, `GET …/messages?limit=3` pour l’aperçu (dix conversations au plus) et les routes d’acquittement existantes.

## Dossiers, forums, modération complète et outils vocaux (J27)

Migration `0026_j27_moderation_forums.sql` : colonne `guild_folders_json` (`'[]'` par défaut) de `user_ui_preferences` ; tables `forum_channels (channel_id, auto_archive_secs)` (1, 3 ou 7 jours, 3 par défaut), `forum_tags (id, channel_id, name, emoji, moderated, position)` (nom unique par forum, 1 à 20 caractères), `forum_posts (thread_id, channel_id, pinned, locked, last_activity_at)`, `forum_post_tags (thread_id, tag_id)`, `automod_rules (id, guild_id, name, enabled, trigger_type, trigger_metadata_json, actions_json, exempt_roles_json, exempt_channels_json, creator_id, created_at, updated_at)` et `automod_alerts (message_id, rule_id, rule_name, trigger_type, channel_id, matched, blocked, timeout_secs)`, toutes en cascade vers leur salon, leur fil, leur guilde ou leur message. La colonne `channels.kind` garde sa contrainte (`text`, `voice`, `category`) : un salon forum y est enregistré `text` et c’est sa ligne de `forum_channels` qui en fait un forum ; l’API le renvoie toujours avec `kind: "forum"`.

### Dossiers de serveurs

- `GET` et `PATCH /users/@me/preferences` sont des alias de `GET` et `PATCH /users/@me/settings`. `ui.guild_folders` est une liste ordonnée d’entrées `{ id, name?, color?, guild_ids }` qui décrit le rail de serveurs : une entrée `id: null` est un serveur hors dossier (exactement un `guild_ids`), une entrée à `id` entier est un dossier (au moins un serveur, `name` de 32 caractères au plus, blanc ⇒ absent, `color` RVB 24 bits). Un serveur figure dans une seule entrée, les `id` de dossier sont uniques, 250 entrées et 500 serveurs au plus ; sinon 400 avec la raison. Le champ remplace la liste entière ; il est absent de la réponse quand la liste est vide.
- À la lecture (`GET`, `READY`, `USER_SETTINGS_UPDATE`), le serveur retire les serveurs que l’utilisateur a quittés et les dossiers devenus vides. Un serveur rejoint après coup n’apparaît dans aucune entrée : le client le place en fin de rail.

### Salons forum

- `POST /guilds/{id}/channels` accepte `kind: "forum"`. Un forum a un sujet (ses consignes) et un mode lent (cadence de création des posts) comme un salon texte. `POST /channels/{id}/messages` y répond 400 : un forum ne prend que des posts.
- `GET /channels/{id}/forum` : `{ channel_id, auto_archive_secs, tags }` (tags par position). `PATCH /channels/{id}/forum` avec `auto_archive_secs` (86400, 259200 ou 604800) : `MANAGE_CHANNELS`. Émet `FORUM_UPDATE`.
- `POST /channels/{id}/forum/tags` avec `{ name, emoji?, moderated? }`, `PATCH …/tags/{tag_id}` (`name`, `emoji` annulable, `moderated`, `position`) et `DELETE` : `MANAGE_CHANNELS`, 20 tags par forum, nom unique (400 sinon). Un tag `moderated` ne peut être posé ou retiré d’un post que par un modérateur (`MANAGE_MESSAGES`). Émet `FORUM_UPDATE`. Supprimer un tag le retire des posts.
- `POST /channels/{id}/forum/posts` avec `{ title, content, tag_ids?, attachment_ids? }` : `SEND_MESSAGES` (et `ATTACH_FILES` pour les fichiers), 403 `40035` pendant une exclusion temporaire, titre de 1 à 100 caractères, 5 tags au plus, contenu ou pièce jointe requis, 5 posts par minute et 10 000 posts par forum. Le premier message est un message du forum (il passe par AutoMod, le mode lent et les mentions) ; le post est un fil dont il est le message de départ. Réponse : le post `{ thread, tag_ids, pinned, locked, last_activity_at, preview, attachment_count }` (`preview` : 200 caractères du premier message). Émet `MESSAGE_CREATE`, `THREAD_CREATE` et `FORUM_POST_UPDATE`.
- `GET /channels/{id}/forum/posts?tags=1,2&q=&sort=activity|created&archived=true|false&limit=&offset=` : `{ posts, total, has_more }`. Les posts épinglés d’abord, puis par activité récente (dernière réponse) ou par date de création ; `tags` garde les posts qui portent au moins un des tags, `q` cherche dans le titre (100 caractères au plus, casse ignorée pour l’ASCII), `limit` de 1 à 50 (25 par défaut).
- `GET /channels/{id}/forum/posts/{thread_id}` ; `PATCH` avec `title`, `tag_ids`, `archived` (créateur ou modérateur) et `pinned`, `locked` (modérateur, 403 sinon). Un post verrouillé ne se modifie plus que par un modérateur. Rouvrir un post remet son activité à maintenant. Une action d’un modérateur sur le post d’autrui est inscrite au journal d’audit (`forum_post_update`).
- Les réponses passent par `POST /threads/{id}/messages`. Sur un post verrouillé, un membre sans `MANAGE_MESSAGES` reçoit 400 `40036` ; sur un post archivé non verrouillé, la réponse est acceptée et rouvre le post (contrairement à un fil de salon texte, `40033`). Chaque réponse avance `last_activity_at` et émet `FORUM_POST_UPDATE`.
- Archivage automatique : toutes les 15 s, le serveur archive les posts non épinglés dont la dernière activité date de plus de `auto_archive_secs`, et émet `THREAD_UPDATE` et `FORUM_POST_UPDATE`.

### Exclusion temporaire

- `PATCH /guilds/{id}/members/{user_id}/timeout` avec `{ duration_secs, reason? }` : `duration_secs` vaut 60, 600, 3600 ou 86400, ou `null` pour lever l’exclusion. `MODERATE_MEMBERS`, hiérarchie des rôles, ni soi-même, ni le propriétaire, ni un administrateur. Réponse et événement : `GUILD_MEMBER_UPDATE` avec `communication_disabled_until`. L’ancienne route `PATCH /guilds/{id}/members/{user_id}` (`communication_disabled_until` libre, 28 jours au plus) reste.
- Tant que l’exclusion court, le serveur refuse avec 403 `40035` (`communication is disabled by a timeout until <date>`) l’envoi et la modification de messages, les réactions, les fils, les posts de forum, les sondages, les sons du soundboard, les emojis et la connexion vocale ; un membre exclu en vocal est déconnecté.

### AutoMod

- `GET` et `POST /guilds/{id}/automod/rules`, `GET`, `PATCH` et `DELETE /guilds/{id}/automod/rules/{rule_id}` : `MANAGE_GUILD`, 25 règles par serveur, 30 changements par minute. Une règle : `{ id, guild_id, name, enabled, trigger_type, trigger_metadata, actions, exempt_role_ids, exempt_channel_ids, creator_id, created_at, updated_at }`. `trigger_type` ne change plus après la création. Un salon que l’appelant ne voit pas paraît sous l’identifiant `"0"` : dans l’action `send_alert`, et une seule fois à la fin de `exempt_channel_ids`. Renvoyer `"0"` garde le salon choisi ; les salons exemptés hors de vue sont toujours gardés. Nommer un salon hors de vue est refusé (400).
- Déclencheurs : `keyword` (`trigger_metadata.keywords`, 100 au plus, 60 caractères chacun, casse ignorée ; un mot entier ou une expression sur des frontières de mots, `mot*` pour un préfixe, `*mot` pour un suffixe, `*mot*` pour une sous-chaîne), `link` (lien `http`, `https` ou `www.` vers un hôte qui n’est ni l’instance ni dans `allow_list`, sous-domaines compris), `invite` (lien `…/invite/<code>` d’une autre instance, ou de cette instance vers un autre serveur ; `rcord://invite/<code>` aussi), `mention_spam` (plus de `mention_limit` mentions, de 1 à 50, 5 par défaut ; utilisateurs, rôles et `@everyone` comptent). `keyword` lit aussi le nom et la description des fichiers joints, `link` et `invite` leur description, que l’auteur soit une personne ou une application.
- Actions, chacune au plus une fois : `{ "type": "block_message" }`, `{ "type": "send_alert", "channel_id" }` (salon texte du serveur) et `{ "type": "timeout", "duration_secs" }` (60, 600, 3600 ou 86400).
- Les messages de salon, de fil et de post (titre compris) et leurs modifications passent par les règles actives, sauf ceux du propriétaire et des membres qui ont `MANAGE_GUILD` ou `ADMINISTRATOR`, ceux des rôles exemptés et ceux des salons exemptés (une catégorie exempte ses salons). Si une règle qui bloque se déclenche, la réponse est 400 `40034` `message blocked by the AutoMod rule "<nom>" (<élément trouvé>)` et rien n’est enregistré. Chaque règle déclenchée exécute ses autres actions : l’alerte est un message du salon de logs, au nom de l’auteur, avec `automod: { rule_id, rule_name, trigger_type, channel_id, matched?, blocked, timeout_secs? }` ; l’exclusion automatique est inscrite au journal sans acteur, raison `AutoMod: <nom>`.

### Journal d’audit

- Nouveaux types : `automod_rule_create`, `automod_rule_update`, `automod_rule_delete`, `automod_block_message` (acteur nul, cible : l’auteur), `member_move`, `member_server_mute`, `member_server_deafen`, `member_disconnect` (une entrée par changement de `PATCH …/voice`), `forum_tag_create`, `forum_tag_update`, `forum_tag_delete`, `forum_post_update`, `emoji_create`, `emoji_delete`. `member_voice_moderate` reste lisible pour les entrées d’avant J27.
- `forum_tag_update` et `forum_post_update` portent `channel_id`, l’identifiant du forum, dans `changes` (J63b). Un compte protégé ne reçoit aucune entrée écrite depuis J63b qui désigne un salon 18+, même supprimé depuis : salon visé, `channel_id` des changements (ancien et nouveau pour `member_move`), salon du fil ou du tag.
- `GET /guilds/{id}/audit-logs?action_type=&actor_id=&before=&limit=` (inchangé) : `VIEW_AUDIT_LOG`.

### Outils vocaux d’administration

- `PATCH /guilds/{id}/members/{user_id}/voice` est un alias de `PATCH /guilds/{id}/voice-states/{user_id}` : `channel_id` (`MOVE_MEMBERS`), `server_mute` (`MUTE_MEMBERS`), `server_deaf` (`DEAFEN_MEMBERS`), `disconnect`. Vers un salon qui n’existe pas, qui est dans un autre serveur ou que l’appelant ne voit pas, la réponse est la même : 404, même message, après les mêmes lectures ; un salon visible qui n’est pas vocal répond 400, un salon vocal visible où l’appelant n’a pas `MOVE_MEMBERS` répond 403. Le SFU et le relais n’acheminent aucune trame d’un membre `server_mute` et n’en envoient aucune à un membre `server_deaf` ; l’état suit le membre déplacé.
- Voix prioritaire : permission `PRIORITY_SPEAKER` (`1 << 19`, réglable par salon). `PATCH /voice/state` avec `{ "priority_speaking": true|false }` dans un salon vocal de serveur : 403 sans la permission, 400 dans un appel privé ou pendant un mute serveur. Le drapeau part dans `VOICE_STATE_UPDATE` (`priority_speaking: true`, absent sinon) ; il retombe au déplacement, au départ, au mute serveur et à la perte de la permission. L’atténuation des autres participants (25 %, rampe de 250 ms) est faite par chaque client pendant que l’intervenant prioritaire parle.

## Spoilers, bloc-notes privé, fils et événements v2, archives (J28)

Migration `0027_j28_notes_spoilers_event_reminders.sql` : colonne `spoiler` (0 ou 1) de `attachments`, mise à 1 pour les fichiers déjà nommés `SPOILER_…` ; colonne `saved_notes` (0 ou 1) de `dm_channels` avec un index unique partiel `(owner_id) WHERE saved_notes = 1` ; colonne `reminded_for` de `guild_event_rsvps` (heure de début pour laquelle le rappel est parti, ou déjà passée au moment de l’intérêt) ; index partiel des événements `scheduled` par `starts_at`.

### Pièces jointes marquées spoiler

- `POST /uploads` accepte un champ `spoiler` (`true` ou `1`, `false`, `0` ou vide ; autre valeur : 400). Un fichier dont le nom commence par `SPOILER_` (casse ignorée) est aussi marqué. Le nom du fichier n’est jamais modifié.
- `PATCH /uploads/{attachment_id}` avec `{ "spoiler": true|false }` change le drapeau d’un téléversement **en attente** de son auteur (30 changements par 10 minutes) ; 404 pour un fichier d’autrui ou déjà rattaché à un message. Réponse : la pièce jointe.
- Toute pièce jointe (`Attachment`, dans les messages de salon, de fil, de post et privés, `MESSAGE_CREATE`, `DM_MESSAGE_CREATE`) porte `spoiler: true` quand elle est marquée ; le champ est absent sinon. Le serveur ne floute rien : c’est le client qui voile l’aperçu.

### Messages enregistrés (bloc-notes privé)

- `POST /users/@me/saved-channel` (30 par minute) renvoie le salon privé personnel de l’appelant et le crée à la première demande : une conversation `is_group: false`, `saved_notes: true`, `owner_id` égal à l’appelant et un seul destinataire, lui. Deux appels simultanés renvoient le même salon. À la création, `DM_UPDATE` part vers toutes les sessions de l’utilisateur.
- `READY` porte `saved_channel_id` quand le salon existe. `GET /dms` le liste en premier. Il passe par toutes les routes de `/dms/{id}/…` (messages, pièces jointes jusqu’à la limite normale, réactions, épingles, sondages, modification, aperçus de liens) et par la recherche `GET /dms/search` (index FTS5 `dm_messages_fts`) ; personne d’autre n’y accède (404). Les appels y sont refusés (400 `the saved messages channel has no calls` sur `…/call/ring` et `POST /voice/join` avec `dm_id`), comme l’ajout de destinataires (400). `POST /dms` vers soi-même reste refusé (400) et `open_direct` ne le renvoie jamais.
- La suppression du compte efface le salon, ses messages et leurs fichiers.
- « Transférer vers Messages enregistrés » est fait par le client : il lit le message avec ses droits, recopie les pièces jointes (25 Mo par fichier, 50 Mo et 10 fichiers par transfert, voix et drapeau spoiler conservés) par `POST /uploads` vers le salon, puis poste `> ↪ Transféré de **auteur** · lieu · lien du message` suivi du texte.

### Fils enrichis

- Les réponses d’un fil prennent des pièces jointes par `attachment_ids` de `POST /threads/{id}/messages`, téléversées vers le salon parent (`POST /uploads` avec `channel_id` du parent, `ATTACH_FILES`). Les réactions d’une réponse passent par `PUT`, `DELETE` et `GET /channels/{parent}/messages/{id}/reactions/{emoji}` avec la vérification d’accès du salon parent ; `REACTION_ADD` et `REACTION_REMOVE` partent vers les membres qui voient le parent. Aucune nouvelle route.

### Rappels d’événements

- `PUT /guilds/{id}/events/{event_id}/interested` sur un événement `scheduled` arme un rappel système 15 minutes avant `starts_at` (`GUILD_EVENT_REMINDER_LEAD_SECS`, 900 s). Si l’événement commence dans moins de 15 minutes, aucun rappel n’est armé. La réponse et `GET /guilds/{id}/events` portent `reminder_at` (secondes Unix) tant que le rappel est armé pour l’appelant ; le champ est absent des diffusions `GUILD_EVENT_*`.
- `DELETE …/interested`, l’annulation (`status: "canceled"`), le passage à `active` et la suppression de l’événement désarment le rappel ; un changement de `starts_at` le réarme pour la nouvelle heure, même s’il était déjà parti.
- Toutes les 5 s, la boucle des rappels de J23 (`timers.rs`) déclenche en un `UPDATE … RETURNING` les rappels dus des événements `scheduled` pas encore commencés, une seule fois par heure de début, et envoie `GUILD_EVENT_REMINDER` à chaque membre intéressé qui est encore membre du serveur.

### Archives Markdown et HTML

- Aucune route nouvelle : l’interface exporte un salon, un fil ou une conversation privée en paginant `GET /channels/{id}/messages`, `GET /threads/{id}/messages` ou `GET /dms/{id}/messages` (100 par page, 500, 2 000 ou 10 000 messages au plus) avec les droits de l’utilisateur. Les pièces jointes y figurent par leur adresse stable `…/api/v1/attachments/{id}` (authentifiée), jamais par une URL signée ; l’HTML peut embarquer les images en data-URI (4 Mo par image, 40 Mo au total), sous une CSP `default-src 'none'; img-src data:; style-src 'unsafe-inline'`, sans script.

## Volumes par utilisateur et consentement au Replay vocal (J29)

- `ui.user_volumes` dans `GET` et `PATCH /users/@me/settings` (et l’alias `/users/@me/preferences`) : objet `{ "<user_id>": <pourcentage> }`, entiers de 0 à 200, 500 entrées au plus ; une entrée à 100 est retirée (valeur par défaut) ; omis quand il est vide. Un `PATCH` remplace l’objet entier ; 400 si une valeur dépasse 200 ou s’il y a plus de 500 entrées, 422 si une clé n’est pas un identifiant. Gardé dans `user_ui_preferences.user_volumes_json` (migration `0028`), poussé aux autres sessions par `USER_SETTINGS_UPDATE`, compris dans l’export. Le client garde aussi sa copie (`localStorage` `rcord.userVolumes`) ; au `READY`, le serveur l’emporte, sauf à la toute première synchronisation d’un compte dont le serveur n’a rien : la copie locale est alors envoyée, une seule fois, et seulement si elle appartient à ce compte. Un glisser du curseur n’envoie qu’un `PATCH`, 800 ms après le dernier mouvement.
- `PATCH /voice/state` accepte `allow_voice_replay` (booléen, 120 accords par minute, seau propre `voice-replay` ; un retrait n’y compte pas, seule la limite générale des requêtes s’applique) ; 400 hors d’un salon vocal ou avec un corps vide, 422 pour une valeur non booléenne. La réponse et `VOICE_STATE_UPDATE` portent `allow_voice_replay: true` tant que le drapeau est posé. Détails dans `voice.md` (« Replay vocal de 30 secondes »).
- `PATCH /voice/state` accepte `allow_stream_clips` (J61b ; booléen, 120 accords par minute, seau propre `voice-clips` ; un retrait n’y compte pas, seule la limite générale des requêtes s’applique), avec les mêmes réponses que `allow_voice_replay`. Détails dans `voice.md` (« Clips vidéo d’un partage »).
- `POST /voice/agreements` (J61b) : `{ "nonce" }`, 1 à 64 caractères ASCII imprimables. 202 sans corps ; la réponse arrive par le gateway (`VOICE_AGREEMENTS`). 400 pour un `nonce` invalide, hors d’un salon vocal, ou si la place est tenue par un autre appareil du compte ; 429 au-delà de 120 par minute.

## Watch Together, tableau blanc et conversations secrètes (J30)

### Watch Together

- `GET /voice/watch` : état de la session du salon vocal ou de l’appel où se trouve l’appelant, `{ channel_id, guild_id?, dm_id?, state, server_time_ms }` ; `state` vaut `null` sans session. 400 hors d’un salon vocal ou d’un appel, contrôles d’accès d’un appel privé comme `POST /voice/join`.
- `POST /voice/watch` : une commande `{ "action": … }` ; réponse de même forme que `GET`. 40 commandes par 10 secondes et par utilisateur (429 au-delà). Actions :
  - `start` (`url` facultatif, `shared_control` facultatif) : crée la session avec l’appelant pour hôte s’il n’y en a pas ; avec `url`, ajoute la vidéo (lancée aussitôt si rien ne joue) ;
  - `enqueue` (`url`) : n’importe quel participant ; 10 vidéos en attente par personne, 50 au total ;
  - `remove` (`entry_id`) : l’auteur de l’entrée ou un contrôleur ; sur la vidéo en cours, passe à la suivante ;
  - `play` (`entry_id`, `position_secs`, `duration_secs` facultatif), `pause` (`entry_id`, `position_secs`), `seek` (`entry_id`, `position_secs`), `skip` (`entry_id`), `title` (`entry_id`, `title`) : contrôleurs seulement (l’hôte, ou tout le salon quand `shared_control` est vrai) ;
  - `ended` (`entry_id`) : n’importe quel participant ; ne fait avancer la file qu’une fois par entrée, et seulement pour un contrôleur ou quand la position réelle atteint la durée connue à 5 s près ;
  - `set_shared` (`shared_control`), `transfer` (`host_id`, un participant présent), `stop` : hôte seulement.
- `url` accepte un identifiant de 11 caractères ou un lien `https://` de `youtube.com` (`watch?v=`, `shorts/`, `embed/`, `live/`), `m.`, `music.`, `youtu.be/` ou `youtube-nocookie.com/embed/` ; tout le reste est refusé (400). Les positions sont des secondes finies entre 0 et 48 heures (400 sinon).
- Codes : 403 pour une commande réservée à l’hôte ou aux contrôleurs, 404 pour une commande autre que `start` sans session, 400 pour un `entry_id` inconnu, une vidéo invalide ou une file pleine. `skip` et `ended` d’une entrée qui n’est plus en cours ne changent rien (200, même révision).
- `state` : `channel_id`, `guild_id` ou `dm_id`, `host_id`, `shared_control`, `current` et `queue` (`entry_id`, `video_id`, `title?`, `added_by`), `playing`, `position_secs`, `duration_secs?`, `updated_at_ms` (horloge du serveur) et `revision` (croît à chaque changement). Position réelle : `position_secs + (server_time_ms - updated_at_ms) / 1000` pendant la lecture, bornée par `duration_secs`.
- L’état vit en mémoire dans le registre vocal, à côté du mode du salon : il disparaît quand le salon se vide ou que l’appel se termine ; l’hôte qui part le transmet au participant arrivé le plus tôt. Aucune vidéo ne passe par le serveur : le lecteur `youtube-nocookie.com` (seule origine de `frame-src`) est piloté par l’interface.

### Tableau blanc collaboratif

- `POST /channels/{channel_id}/whiteboard` (salon texte ou vocal visible ; `Category` et `Forum` refusés en 400) et `POST /dms/{dm_id}/whiteboard` (destinataire non bloqué ; conversation secrète refusée en 400) : rejoint le tableau du salon, créé à la première jonction, et renvoie `{ channel_id, guild_id?, opened_by, items, viewers, can_draw, can_moderate }`. `can_draw` : `SEND_MESSAGES` dans un salon texte, `CONNECT` dans un salon vocal, faux pendant une exclusion temporaire, vrai dans une conversation ; `can_moderate` : `MANAGE_MESSAGES` (le créateur du tableau modère aussi). 20 jonctions par minute ; 25 participants par tableau, 3 tableaux ouverts par personne (400 au-delà).
- `GET` sur les mêmes chemins : l’instantané pour un participant (404 sinon) ; `DELETE` : quitter (toujours `ok`).
- Les opérations passent par l’opcode 14 du gateway (voir `gateway.md`). Le tableau reste en mémoire tant qu’il a un participant : il disparaît avec le dernier départ, à la fermeture de la dernière connexion gateway du dernier participant ou après 2 heures sans tracé. 2 000 éléments et 120 000 points par tableau.

### Conversations secrètes chiffrées de bout en bout

- `GET /users/@me/e2ee-key` (200 `null` sans clé depuis J47d, 404 avant), `PUT /users/@me/e2ee-key` `{ public_key_jwk }` (10 par heure) : publie la clé publique d’identité ECDH P-256 de l’appareil. Le JWK n’admet que `kty: "EC"`, `crv: "P-256"`, `x` et `y` (32 octets en base64url sans remplissage), plus `ext` et `key_ops` ignorés ; un membre `d` (clé privée) ou tout autre membre est refusé (400). Réponse `{ user_id, public_key_jwk, key_id, updated_at }`, `key_id` étant les 8 premiers octets, en hexadécimal, du SHA-256 du point brut `04 ‖ x ‖ y`. Gardée dans `user_e2ee_keys` (migration `0029`), effacée avec le compte.
- `GET /users/{user_id}/e2ee-key` : la clé d’un utilisateur dont le profil est visible ou avec qui l’on partage une conversation secrète (404 sinon), 120 par minute.
- `POST /dms/secret` `{ recipient_id }` : ouvre (ou retrouve) la conversation secrète 1 à 1 avec ce destinataire, distincte de la conversation ordinaire (`is_encrypted: true` dans `DmChannel`), avec les règles d’admission de `POST /dms`. 400 `40038` tant que l’un des deux n’a pas publié de clé.
- `POST /dms/{dm_id}/messages` dans une conversation secrète : `{ content: "", encrypted: { ciphertext, nonce, sender_key_id }, reply_to?, silent?, ttl_secs? }` ; `ciphertext` (AES-256-GCM, étiquette comprise, 24 576 caractères au plus) et `nonce` (12 octets) en base64url, `sender_key_id` égal au `key_id` publié par l’auteur. Refusés en 400 `40037` : un `content` non vide, l’absence de `encrypted`, des pièces jointes, un sondage, et `encrypted` dans une conversation ordinaire ; 400 `40038` si `sender_key_id` n’est pas la clé publiée. Les messages portent `encrypted` et un `content` vide ; ils ne sont ni indexés dans `dm_messages_fts`, ni analysés pour les mentions ou les aperçus de liens.
- Dans une conversation secrète : `PATCH …/messages/{id}`, `PUT …/poll/votes`, `POST /uploads` vers ce `dm_id` répondent 400 `40037` ; `POST …/call/ring` et `POST /voice/join` 400 ; le tableau blanc 400. Réactions, épingles, suppression (qui efface `ciphertext`, `nonce` et `sender_key_id`), messages silencieux et éphémères restent permis.
- Le serveur ne déchiffre rien et ne voit aucune clé privée : dérivation ECDH P-256 puis HKDF-SHA256 (sel : SHA-256 de `rcord-e2ee-v1` suivi des deux points bruts triés, info `rcord secret dm v1:<dm_id>`) et AES-256-GCM avec les données associées `<dm_id>:<author_id>:<sender_key_id>`, tout dans le navigateur ou WebView2. Code de sécurité : 60 chiffres (deux empreintes SHA-512 itérées 5 200 fois, une par participant, triées par identifiant) et 16 emojis dérivés des deux points triés.

### Conversations secrètes v3 : appareils, pré-clés et Double Ratchet (J59b)

- Identité : `PUT /users/@me/e2ee-key` accepte `{ public_key_jwk, signing_key_jwk? }`. `signing_key_jwk` est la clé publique ECDSA P-256 de signature, différente de la clé d’échange (400 sinon). Les réponses de `GET /users/@me/e2ee-key` et `GET /users/{user_id}/e2ee-key` ajoutent `signing_key_jwk` et `signing_key_id` quand elle existe. Ajouter une clé de signature à une clé d’échange déjà publiée, ou changer l’une des deux, exige une confirmation sudo fraîche (403 `40058`) ; publier les deux ensemble la première fois n’en demande pas. Tout changement de l’une des deux clés efface la liste d’appareils et leurs pré-clés.
- `GET /users/@me/e2ee-devices` (200 `null` sans liste) et `PUT /users/@me/e2ee-devices` `{ payload, signature }` (30 par heure) : liste signée des appareils. `payload` est le base64url sans remplissage des octets UTF-8 de `{ v: 3, kind: "rcord-e2ee-devices", user_id, version, issued_at, identity_key_id, signing_key_id, devices: [{ id, key, added_at }] }` (6 144 octets au plus, champs inconnus refusés), `signature` la signature ECDSA P-256 SHA-256 de ces octets au format IEEE P1363 (64 octets, 86 caractères). Le serveur vérifie la signature avec la clé de signature publiée, `user_id`, `identity_key_id` et `signing_key_id`, 1 à 5 appareils, chaque `id` égal aux 8 premiers octets en hexadécimal du SHA-256 du point brut de sa clé, et une `version` strictement plus grande que la précédente (sinon 400 `40152`). Retirer un appareil de la liste efface ses pré-clés. Réponse `{ user_id, version, payload, signature, updated_at }`.
- `GET /users/{user_id}/e2ee-devices` : la liste d’un utilisateur dont la clé est visible (mêmes règles que `GET /users/{user_id}/e2ee-key`, 404 sinon, seau commun de 120 par minute), `null` sans liste. Le client revérifie la signature et refuse une version plus ancienne que la plus haute déjà vue pour cette clé de signature.
- `GET /users/@me/e2ee-devices/{device_id}/prekeys` : le stock `{ device_id, signed_prekey_id, signed_prekey_created_at, one_time_prekeys, highest_one_time_prekey_id, unordered_ids }` d’un appareil de sa liste (404 sinon). `PUT` sur le même chemin `{ signed_prekey?: { id, public_key_jwk, signature }, one_time_prekeys?: [{ id, public_key_jwk }], after? }` (60 par heure, 50 pré-clés à usage unique par requête, 100 en stock au plus) : `signature` signe `rcord-e2ee-spk-v3:<user_id>:<device_id>:<id>:` suivi du point brut de la pré-clé ; les identifiants vont de 1 à 2 147 483 647. Tout refus d’identifiant répond 400 `40152` et ne garde rien de la requête.
- Identifiants des pré-clés à usage unique : sans `after`, ils montent et dépassent `highest_one_time_prekey_id`. Un serveur qui répond `unordered_ids: true` (depuis le 22 décembre 2026) les accepte aussi dans n’importe quel ordre si la requête porte `after`, égal au `highest_one_time_prekey_id` que le client vient de lire ; il la refuse si cette valeur a changé, si elle vaut déjà 2 147 483 647, ou si un identifiant est en stock ou répété. `highest_one_time_prekey_id` augmente à chaque publication acceptée, même quand tous les identifiants sont plus petits : une même requête reçue deux fois n’est prise qu’une fois. Le client officiel tire alors ses identifiants au hasard entre 1 et 2^30 − 1 ; face à un serveur qui n’envoie pas `unordered_ids`, il garde des identifiants croissants.
- `POST /users/{user_id}/e2ee-bundles` `{ device_ids }` (1 à 5 appareils distincts) : pour soi ou pour un correspondant de conversation secrète (404 sinon), 30 demandes par 10 minutes par demandeur et 10 par 10 minutes par paire (429). Réponse `{ user_id, bundles: [{ device_id, device_key, signed_prekey: { id, public_key_jwk, signature }, one_time_prekey }], missing }` ; chaque pré-clé à usage unique est tirée au hasard dans le stock de l’appareil, retirée dans la même transaction et n’est jamais rendue deux fois ; sans stock, `one_time_prekey` vaut `null` et la pré-clé signée sert seule ; un appareil sans pré-clé signée figure dans `missing`.
- Messages v3 : `POST /dms/{dm_id}/messages` accepte `encrypted: { v: 3, ciphertext, nonce, sender_key_id, sender_device_id, keys: [{ device_id, header, key }] }`. Le contenu `{ v: 3, text, files, id, sent_at }` est chiffré une seule fois par AES-256-GCM avec une clé aléatoire de 256 bits ; cette clé est enveloppée pour chaque appareil destinataire (10 au plus, y compris les autres appareils de l’auteur) par une session X3DH puis Double Ratchet. `header` (91 octets, 164 avec la pré-clé du premier message) porte `(dh_pub, n, pn, device_id)` et entre dans les données associées. Le serveur refuse 400 `40152` un `sender_device_id` absent de la liste de l’auteur, et tout envoi v1 ou v2 d’un auteur qui a une liste d’appareils. Le serveur garde `keys` dans `dm_messages.e2ee_envelope` (8 192 caractères au plus) et l’efface avec le message.
- `E2EE_CIPHERTEXT_MAX_CHARS` passe de 32 768 à 65 536 : le pire cas d’un contenu v3 (4 000 caractères et 10 fichiers, échappements JSON compris) dépasse 32 768 caractères une fois chiffré, quel que soit le nombre d’appareils ; les clés par appareil (10 au plus) vont dans `keys`, gardé à part sous 8 192 caractères (test `the_largest_version_3_message_fits_with_ten_recipient_devices`).
- Événements : `E2EE_DEVICES_UPDATE` `{ user_id, version, dm_ids }` à l’utilisateur et à ses correspondants de conversations secrètes quand sa liste change (chaque correspondant ne reçoit dans `dm_ids` que les conversations secrètes qu’il partage avec l’utilisateur, l’utilisateur les reçoit toutes ; de même pour `E2EE_KEY_UPDATE` depuis l’audit J59b) ; `E2EE_PREKEYS_LOW` `{ device_id, remaining }` au seul propriétaire quand un appareil passe sous 10 pré-clés à usage unique. Aucun robot ne les reçoit.
- Code ajouté par J59b : 40152 liste d’appareils, pré-clés ou appareil émetteur invalides ou périmés (signature fausse, version ancienne, appareil absent de la liste, identifiant déjà pris, stock plein, envoi v1 ou v2 après la création d’une liste).
- Vecteurs de test : `docs/protocol/e2ee-v3-vectors.json` (générés par `apps/desktop/ui/scripts/e2ee-vectors.mjs`), rejoués octet par octet par `apps/desktop/ui/tests/j59b.test.ts` et vérifiés côté serveur par `the_shared_vectors_verify_with_the_server_implementation`. Les clés privées (`d`) qu’ils contiennent sont des clés de test jetables, sans usage hors de ces tests.

## Webhooks entrants, applications, robots, commandes et interactions (J31)

### Comptes robots et authentification

- Une application possède un compte robot : une ligne `users` avec `is_bot = 1` (migration `0030`), un nom `<nom>~<6 chiffres>` (le `~` est refusé à l’inscription et à la connexion), une empreinte de mot de passe inutilisable et un refus explicite de `POST /auth/login`. `User.bot` (`true`, absent sinon) apparaît dans `GET /users/me`, `GET /users/{id}`, `GET /guilds/{id}/members`, `GUILD_MEMBER_ADD`, les réactions et les mentions résolues ; les messages portent `author_bot`.
- Le robot s’authentifie par `Authorization: Bot <jeton>` (64 caractères hexadécimaux, 32 octets aléatoires). Le serveur ne garde que l’empreinte SHA-256 (`applications.bot_token_hash`), comme pour les sessions ; le jeton n’est affiché qu’à la création de l’application et à chaque réinitialisation. `Bearer <jeton du robot>` est refusé (401).
- Routes ouvertes à un robot, avec exactement les mêmes contrôles de membre, de rôles et d’héritage de catégorie qu’une personne : `GET /users/me`, `GET /guilds`, `GET /guilds/{id}`, `GET /guilds/{id}/counts`, `GET /guilds/{id}/members`, `GET /guilds/{id}/channels`, `GET /guilds/{id}/roles`, `DELETE /guilds/{id}/members/me`, `GET`/`POST /channels/{id}/messages`, `PATCH`/`DELETE /channels/{id}/messages/{message_id}`, `POST /channels/{id}/typing`, `GET`/`PUT /applications/{id}/commands` (son application seulement) ; toute autre route répond 401 à un robot. Deux routes sont réservées au bot officiel et répondent 403 à tout autre robot : `GET /official-bot/ai` et, depuis J51e, `GET /guilds/{id}/members/{user_id}/activities`.
- Plafond REST propre à chaque robot : 20 requêtes par 10 secondes (429 `40029`), compté avant tout traitement, réponses d’interaction comprises ; il s’ajoute au plafond par adresse.
- Pas d’amitié ni de conversation privée avec un robot : `POST /friends` et `POST /dms` répondent 400 `40048`.

### Applications et Portail Développeur

- `GET /applications` : les applications de l’appelant (personne seulement). `POST /applications` `{ name, description? }` (2 à 32 caractères imprimables, description de 400 caractères au plus) : crée l’application et son robot, renvoie `{ application, token }` ; 10 applications par compte (400 `40040`).
- `Application` : `id`, `owner_id`, `name`, `description`, `icon_url` (avatar du robot), `bot` (`User`), `intents` (masque), `created_at`, `command_count`, `guild_count`.
- `GET`, `PATCH { name?, description? }`, `DELETE /applications/{id}` : propriétaire seulement (404 sinon). La suppression retire le robot de tous ses serveurs (`GUILD_MEMBER_REMOVE`, rôles dédiés supprimés), met son compte en tombeau et coupe ses sessions gateway. Supprimer son compte supprime ses applications.
- `POST /applications/{id}/avatar` (fichier image, mêmes règles que `POST /users/@me/avatar`), `DELETE /applications/{id}/avatar`.
- `POST /applications/{id}/bot/reset-token` : nouveau jeton `{ application_id, token }` ; l’ancien cesse aussitôt de fonctionner, les sessions gateway du robot reçoivent `Invalid Session` et il quitte les salons vocaux où il jouait.
- `PUT` (ou `PATCH`) `/applications/{id}/intents` `{ intents }` : masque des intents (voir `gateway.md`), appliqué sans reconnexion aux sessions ouvertes.

### Installation `/bot-invite`

- Lien : `/bot-invite/<application_id>?permissions=<masque>`, page de l’interface (servie comme toute page inconnue par `RCORD_UI_DIR`, ou par `try_files` de Caddy).
- `GET /applications/{id}/install` (toute personne connectée) : `{ id, name, description, icon_url, verified, bot, guilds, reads_messages }`, `verified` disant si l’administration de l’instance a vérifié l’application, `reads_messages` (S5) si le robot a l’intent `MESSAGE_CONTENT` à cet instant, `guilds` listant les serveurs où l’appelant a `MANAGE_GUILD` (`id`, `name`, `icon_url`, `installed`).
- `POST /applications/{id}/install` `{ guild_id, permissions, shown? }` : `shown` `{ name, icon_url, verified }` est ce que la page montrait à la personne ; si le nom, l’image ou la marque ont changé depuis, rien n’est installé et la réponse est 403 `40183` (relire la fiche, puis redemander). L’entrée du robot, son rôle et son installation s’écrivent ensemble : un refus ne laisse aucun rôle. Exige `MANAGE_GUILD` (403), refuse un robot banni (403) ; borne `permissions` aux droits de l’installateur (tous pour le propriétaire ou un administrateur), crée un rôle au nom de l’application en position 1 (sous l’installateur, 403 sinon), l’attribue au robot, l’ajoute au serveur (`GUILD_CREATE` au robot, `GUILD_ROLE_CREATE`, `GUILD_MEMBER_ADD`, `GUILD_MEMBER_UPDATE`) et journalise `bot_add`. Réponse `ApplicationInstall` : `guild_id`, `application_id`, `role_id`, `permissions`, `installed`, `bot`, `name`, `icon_url`. Une réinstallation est idempotente (même rôle). 10 installations par minute et par personne.
- `GET /guilds/{id}/applications` (`MANAGE_GUILD`) : les robots du serveur, même forme. Le départ, l’expulsion ou le bannissement d’un robot supprime son rôle dédié.

### Webhooks entrants

- Permission `MANAGE_WEBHOOKS` (`1 << 20`, propre au serveur, absente des permissions de départ) ; `MANAGE_GUILD` suffit aussi.
- `GET /guilds/{id}/webhooks` : la liste, sans jeton. `POST /guilds/{id}/webhooks` `{ channel_id, name, avatar_url? }` (salon texte du serveur, nom de 1 à 80 caractères, 50 webhooks par serveur) : renvoie le webhook avec `token` et `url` (`/api/v1/webhooks/<id>/<jeton>`), affichés cette seule fois ; seul le SHA-256 du jeton est gardé. `DELETE /webhooks/{id}`. Journal : `webhook_create`, `webhook_delete`.
- `POST /webhooks/{id}/{token}` (sans authentification) `{ content?, username?, avatar_url?, embeds? }` : publie dans le salon du webhook (404 pour un identifiant ou un jeton inconnu, contrôle en temps constant) ; 5 exécutions par 5 secondes et par webhook (429), comptées après la vérification du jeton. Le message (réponse 200, `MESSAGE_CREATE`) a pour auteur la ligne `users` du webhook (son identifiant), `author_bot: true` et `app.webhook_id`, `app.author_name` (nom surchargé ou celui du webhook), `app.author_avatar_url`, `app.embeds`. Mentions résolues sans `@everyone`, AutoMod appliqué. Un webhook supprimé laisse ses messages avec leur nom.
- `avatar_url` et les miniatures d’embed : un chemin d’un média de ce serveur (`/api/v1/avatars/`, `/api/v1/emojis/`, `/api/v1/embeds/thumb/`, `/api/v1/app-media/`) ou un lien `https://` vers un hôte public, téléchargé par le client borné de J18 (DNS vérifié, adresses internes refusées, 4 Mio, 4 s), ré-encodé et servi sous `/api/v1/app-media/<nom>?sig=` ; tout autre adresse est refusée (400 `40046`).

### Embeds riches et composants

- `Message.app` (`AppMessage`, absent pour un message ordinaire) : `application_id?`, `webhook_id?`, `author_name?`, `author_avatar_url?`, `embeds`, `components`, `interaction?` (`{ id, name, user_id }` de l’interaction qui a produit le message), `ephemeral?`. Gardé dans `message_app_data`, distinct de `Message.embeds` (aperçus de liens).
- `RichEmbed` : `title` (256), `description` (4 096), `url` (`https://`), `color` (0 à 16 777 215), `fields` (25 au plus, `name` 256, `value` 1 024, `inline`), `footer.text` (2 048), `thumbnail.url` ; 10 embeds et 6 000 caractères au plus par message.
- `components` : 5 rangées au plus (`{ components: [...] }`), 5 boutons par rangée ou un menu seul. Bouton `{ type: "button", style: "primary" | "secondary" | "success" | "danger", label?, emoji?, custom_id, disabled? }`, bouton lien `{ style: "link", url }` sans `custom_id` ; menu `{ type: "select", custom_id, placeholder?, options: [{ label, value, description?, emoji?, default? }] (1 à 25), min_values?, max_values?, disabled? }` ; `emoji` d’une option : 32 caractères au plus (J51a-ui). `custom_id` unique dans le message, 100 caractères au plus.
- `POST /channels/{id}/messages` accepte `embeds` et `components` d’un robot seulement (400 `40044` pour une personne).

### Commandes slash

- `PUT /applications/{id}/commands[?guild_id=]` (le robot ou le propriétaire) : remplace les commandes globales (tous les serveurs du robot) ou celles d’un serveur où il est membre ; 50 commandes par application, toutes portées confondues (400 `40047`). `CommandSpec` : `name` (1 à 32 caractères `a-z0-9_-`, unique), `description` (1 à 100), `options` (10 au plus, `{ name, description, type: "string" | "integer" | "boolean" | "user" | "channel", required? }`, obligatoires d’abord). Une commande gardée par son nom garde son identifiant. Émet `APPLICATION_COMMANDS_UPDATE` vers les serveurs concernés. `GET` : les commandes enregistrées.
- `GET /guilds/{id}/commands` (membre) : les commandes utilisables dans le serveur (`AvailableCommand` = commande + `application_name`, `application_icon_url`), celles des robots membres seulement.

### Interactions

- `POST /interactions` (personne) : `{ type: "command", channel_id, command_id, options: [{ name, value }] }` ou `{ type: "component", channel_id, message_id, custom_id, values? }`. Exige `VIEW_CHANNEL` et `SEND_MESSAGES` dans un salon texte (depuis J51c-2, aussi dans le chat d’un salon vocal ou d’une conférence ; toujours 400 dans un forum) et aucune exclusion ; 10 par 10 secondes. Le robot visé se déduit de la commande (portée globale ou de ce serveur) ou de l’auteur du message cliqué et de son `custom_id` enregistré ; options validées (texte de 1 à 1 000 caractères, entier, booléen, membre du serveur, salon visible par l’appelant), valeurs de menu choisies parmi ses options dans ses bornes, boutons liens et désactivés refusés. 403 `40045` si le robot ne voit pas le salon, 400 `40041` s’il n’a pas de session gateway. Réponse 202 `{ id, application_id, deadline_ms: 5000 }`, puis `INTERACTION_CREATE` au robot.
- `POST /interactions/{id}/{token}/callback` (sans authentification, jeton de l’interaction en temps constant, plafond du robot) : `{ type: "channel_message", data: { content?, embeds?, components?, ephemeral? } }` ou `{ type: "update_message", data }` (interaction de composant seulement) ; dans les 5 secondes (404 ensuite), une seule fois (400 `40049`). Une réponse publique passe par le même chemin qu’un message du robot (`SEND_MESSAGES` du robot, mode lent, AutoMod) et porte `app.interaction` ; une réponse éphémère n’est jamais enregistrée : `MESSAGE_CREATE` (`app.ephemeral: true`) vers le seul déclencheur, gardée 15 minutes en mémoire pour ses composants. Plus de 30 secondes après le geste de la personne, une réponse éphémère, sa suite ou sa modification est refusée (404) si elle ne voit plus le salon. `update_message` modifie le message cliqué (`MESSAGE_UPDATE`, à tous ou au seul déclencheur pour un message éphémère). Réponse : le message.
- Registre en mémoire borné : 4 096 interactions en attente et 4 096 messages éphémères.

## Automatisations sans code (J32)

### Règles

- Table `guild_automations` (migration `0031`) : 25 règles par serveur (400 `40050`), toutes exécutées par `rcord-server` lui-même, sans robot ni hébergement externe.
- `GET`, `POST /guilds/{id}/automations` ; `GET`, `PATCH`, `DELETE /guilds/{id}/automations/{automation_id}` : `MANAGE_GUILD` (403 pour un membre, 404 hors du serveur), 30 changements par minute et par personne. Chaque écriture émet `GUILD_AUTOMATIONS_UPDATE` (`{ guild_id }`) vers la guilde et journalise `automation_create`, `automation_update` ou `automation_delete`. Un salon que l’appelant ne voit pas paraît sous l’identifiant `"0"` ; `trigger` et `actions` d’une telle automatisation ne peuvent être renvoyés que tels quels (sinon 400), `name`, `enabled` et `cooldown_secs` restent libres. `keyword_match` sans `channel_id` n’écoute que les salons que voit `created_by`.
- `Automation` : `id`, `guild_id`, `name` (1 à 100 caractères), `enabled`, `trigger`, `actions` (1 à 5, dans l'ordre), `cooldown_secs`, `created_by`, `created_at`. `POST` : `{ name, enabled?, trigger, actions, cooldown_secs? }` ; `PATCH` : chacun de ces champs, facultatif. Un `PATCH` qui ne touche ni `trigger` ni `actions` (interrupteur, nom, délai) ne revérifie pas les rôles et garde l'auteur ; un `PATCH` qui les touche les revérifie contre l'éditeur, qui devient l'auteur.
- Déclencheurs (`trigger.type`) :
  - `member_join` : arrivée d'une personne par invitation (jamais un robot installé).
  - `slash_command` `{ name, description }` : commande sans robot (nom `a-z0-9_-`, 1 à 32 caractères, unique dans le serveur et refusé s'il est déjà pris par un robot : 400 `40052`).
  - `keyword_match` `{ channel_id?, keywords }` : 1 à 10 mots-clés ou expressions (60 caractères, mis en minuscules, `*` pour un préfixe ou un suffixe, même moteur que l'AutoMod), dans un salon texte ou dans tous.
  - `reaction_add` `{ channel_id, message_id, emoji, remove_on_unreact? }` : réaction sur un message ciblé (vrai par défaut : retirer la réaction défait les actions sur les rôles).
- Actions (`actions[].type`) : `assign_role` / `remove_role` `{ role_id }` ; `send_message` `{ channel_id?, content }` ; `send_embed` `{ channel_id?, title, description?, color? }` ; `reply_ephemeral` `{ content }` (commande seulement) ; `send_welcome_dm` `{ content }` (arrivée seulement). Sans `channel_id`, le message part dans le salon du déclenchement ; une arrivée exige un salon. Une commande doit répondre (`reply_ephemeral`, `send_message` ou `send_embed`). Textes de 1 à 2 000 caractères, titre de 256.
- Variables, remplacées en une seule passe : `{user}` (mention `<@id>`, qui notifie), `{username}`, `{server}` (sans `@`, `<`, `>` ni accent grave), `{member_count}` ; une autre accolade reste telle quelle ; le texte produit est borné à 4 000 caractères.

### Exécution et gardes

- Auteur : un compte robot propre au serveur, créé avec la première règle (`automation_identities`, nom `Automatisations~<6 chiffres>`, jamais membre). Messages publiés par le chemin des webhooks (mentions sans `@everyone`, AutoMod appliqué) avec `author_bot: true`, `app.automation_id` et `app.author_name: "Automatisations"` (badge AUTO dans l'interface) ; une réponse à une commande porte `app.interaction`.
- Hiérarchie, à l'écriture : chaque rôle visé doit être sous le rôle le plus haut de l'éditeur et ne porter que des permissions qu'il a (`ADMINISTRATOR` seulement pour le propriétaire ou un administrateur), jamais `@everyone` : sinon 403 `40051`. À l'exécution, le même contrôle est refait contre l'auteur de la règle : un rôle monté depuis, un auteur rétrogradé ou parti font sauter l'action, notée dans le journal.
- Anti-boucle : `keyword_match` n'est appelé que pour un message de salon écrit par une personne (jamais un robot, un webhook ni une automatisation, jamais dans un fil) ; aucune action d'automatisation ne repasse par ce point.
- Délai entre deux déclenchements (`cooldown_secs`, gardé en mémoire) : par règle pour `keyword_match` (5 à 86 400 s, 30 par défaut) ; par règle et par membre pour les trois autres (0 à 86 400 s ; 3 par défaut pour une commande, 0 sinon). Une commande en recharge répond 400 `40053`.
- Journal : `automation_run` par exécution (cible : le membre ; `changes` : `automation_id`, `name`, `trigger`, `reversed`, `channel_id`, `actions` faites, `skipped` avec la raison), trois au plus par 10 secondes, par règle et par membre.
- Une erreur d'automatisation ne fait jamais échouer l'arrivée, le message ou la réaction qui l'a déclenchée (exécution détachée, journal du serveur).

### Commandes sans robot et message privé de bienvenue

- `GET /guilds/{id}/commands` liste d'abord les commandes des automatisations actives : `id` et `application_id` valent l'identifiant de la règle, `automation_id` est présent, `application_name: "Automatisations"`, `options: []`.
- `POST /interactions` `{ type: "command", channel_id, command_id: <règle> }` : exécution immédiate (aucune option acceptée), réponse 202 `{ id, application_id, deadline_ms: 0, automation_id, completed: true }` ; la réponse éphémère (`MESSAGE_CREATE`, `app.ephemeral: true`) part vers le seul déclencheur avant la réponse HTTP. Une règle désactivée ou supprimée répond 404.
- `send_welcome_dm` ouvre (ou retrouve) la conversation privée entre le compte des automatisations et le membre, si ses réglages admettent les messages des membres du serveur et qu'aucun blocage ne s'y oppose ; `DM_MESSAGE_CREATE` aux deux. Répondre dans une conversation 1 à 1 avec un robot répond 400 `40048`.

## Compte système officiel `rcord`, annonces et IA locale de l’instance (J33)

### Compte système

- Migration `0032` : `users.is_system` (0 ou 1, index unique partiel : un seul compte système), `dm_messages.system_notice_kind` (`security`, `announcement`, `moderation`, `export` ou `NULL`), `user_ui_preferences.receive_system_announcements` (1 par défaut), table `system_announcements (id, author_id, severity, title, body, target_user_id, recipient_count, created_at)`.
- `rcord-server` sème le compte au démarrage, de façon idempotente (`username = "rcord"`, `display_name = "rcord"`, hachage inutilisable `!system`, ni administrateur, ni désactivé, ni robot, sessions effacées) ; si un humain possède déjà `rcord`, le compte officiel prend `rcord~official`, nom impossible à inscrire. Son avatar vectoriel est intégré à l’interface (`/brand/rcord-official.svg`) : `avatar_url` reste nul.
- `User.system: true` (omis sinon) sur les profils, les membres, les destinataires de messages privés et les mentions ; `DmChannel.is_system_dm: true` pour le fil 1 à 1 entre `rcord` et un utilisateur ; `DmMessage.system_notice_kind` sur chaque message de ce fil.
- Refus explicites, 403 `40054` (« the official rcord account cannot sign in, be contacted or be changed ») : `POST /auth/login` (avant tout calcul Argon2, sans compteur d’échecs), demande d’ami (par nom ou par identifiant), `PUT /friends/{id}/block`, `POST /dms` (direct, groupe, conversation secrète), `PUT /dms/{id}/recipients/{id}`, `POST /admin/users/{id}/password`, `PATCH /admin/users/{id}`, `POST /admin/users/{id}/revoke-sessions`, `POST /admin/users/{id}/warnings`. `rcord-cli admin promote rcord --yes` ne trouve aucun compte ; la suppression du compte système est impossible, et le compte n’apparaît ni dans `GET /admin/users` ni dans le compte des utilisateurs de `GET /admin/overview`.
- Fil officiel en lecture seule, 403 `40055` : `POST`, `PATCH`, `DELETE` d’un message, réactions, épinglage, frappe, vote, envoi de fichier, renommage, départ (`DELETE /dms/{id}/recipients/@me`), appel, tableau blanc. Lecture, recherche, signets, rappels et `POST /dms/{id}/ack` restent permis. Le fil d’un compte supprimé est effacé avec lui.
- Noms réservés, 400 `40056` : `rcord`, `system`, `système`, `officiel`, `official`, `admin`, `moderator`, `clyde`, et `rcord` accolé à `team`, `staff`, `support`, `bot`, `security`, etc. Comparaison exacte après pliage : minuscules, accents retirés, pleine chasse ramenée à l’ASCII, quelques homoglyphes cyrilliques et grecs, `0 1 3 4 5 7 @ $ !` lus comme des lettres, et tout caractère non alphanumérique retiré (espaces, séparateurs, caractères invisibles et de largeur nulle, diacritiques combinants). Contrôlés : inscription, `display_name`, pseudo de serveur, nom d’application, nom de webhook et nom d’auteur d’un webhook.

### Alertes automatiques

- Envoyées par `rcord` dans le fil officiel, en tâche détachée : une erreur n’affecte jamais la requête d’origine, 20 alertes par heure et par compte au plus. Chacune arrive par `DM_MESSAGE_CREATE` (`channel.is_system_dm: true`, `message.system_notice_kind`).
- `security`, toujours délivrées : connexion depuis un appareil inconnu (jeton d’appareil absent ou étranger) ou depuis une adresse approximative jamais vue dans les sessions du compte (adresse et `User-Agent` nettoyés, 160 caractères) ; changement de mot de passe ; activation et désactivation de la double authentification ; régénération des codes de secours.
- `export`, toujours délivrée : export RGPD généré (`GET /users/@me/export`).
- `moderation`, toujours délivrée : suspension et levée de suspension, changement de quota (`PATCH /admin/users/{id}`), mot de passe réinitialisé par l’administration, avertissement `POST /admin/users/{id}/warnings` `{ reason }` (1 à 1 000 caractères, cité en bloc).
- `announcement` : annonces d’information et de maintenance, soumises à `receive_system_announcements`.

### Annonces officielles

- `POST /admin/system-announcements` (administrateur d’instance) `{ title, body, severity?, target_user_id? }` : titre de 1 à 120 caractères, corps Markdown de 1 à 4 000, sévérité `info` (défaut), `maintenance` ou `security` (une autre valeur : 422), sans caractère de contrôle (hors saut de ligne et tabulation), sans HTML brut (`<` suivi d’une lettre, `/`, `!` ou `?`), sans `javascript:`, `vbscript:` ni `data:text/html` (espaces et entités compris) : 400. Une annonce générale par minute (429, vérifié en base et en mémoire) ; 30 annonces ciblées par minute et par administrateur. Réponse : `SystemAnnouncement` avec `recipient_count`.
- Destinataires : comptes humains, actifs, non supprimés ; une annonce `security` ignore `receive_system_announcements`. Écriture par lots de 100 destinataires, chacun dans une transaction `IMMEDIATE` courte (fil créé au besoin, message, états de lecture), puis diffusion gateway détachée et cadencée (200 ms entre deux lots) pour ne jamais faire déborder le bus d’événements. Contenu : `**[Information|Maintenance|Sécurité] <titre>**` puis le corps.
- `GET /admin/system-announcements` : les 50 dernières annonces. Chaque publication est journalisée (`tracing` : administrateur, sévérité, cible, destinataires).
- `rcord-cli admin announce --title … --body … [--severity info|maintenance|security] [--user <id>]` écrit directement dans la base de `DATABASE_URL` avec la même validation et la même limite d’une annonce générale par minute ; sans gateway, les messages apparaissent au prochain chargement des clients.

### IA locale de l’instance et date d’arrivée

- `GET /instance/status` → `{ version, uptime_secs, ask_enabled, ai_pause? }` (`ask_enabled` vrai seulement si l’IA de l’instance est activée avec une adresse et un modèle, et si l’administrateur a accepté le service extérieur quand il y en a un ; l’adresse n’est jamais renvoyée à un membre). `ai_pause` (J65b) : `awaiting_admin` ou `unverified` (le moteur ne dit pas où il tourne) ; absent, l’IA est éteinte ou prête. Nommée `GET /companion/status` jusqu’à J51d-2 ; l’ancien chemin répond 404. Le client s’en sert pour `/diagnostics`.
- `GET /guilds/{id}/members/{user_id}/joined` → `{ joined_at }` (secondes Unix) : réservé aux membres du serveur, 404 sinon. Depuis J51c-2, ouverte aussi à un robot membre du serveur (`Authorization: Bot`, mêmes contrôles), pour les conditions d’ancienneté des concours de Nex.
- IA locale facultative, désactivée par défaut : `GET` et `PATCH /admin/instance-ai` `{ enabled?, endpoint?, model? }` (administrateur, fenêtre sudo pour `PATCH` ; `rcord-cli admin instance-ai --enabled … --endpoint … --model …`). Nommées `/admin/companion-ai` et `admin companion-ai` jusqu’à J51d-2 (anciens chemins : 404 ; clés `instance_settings` renommées par la migration `0050`, valeurs gardées). Adresse `http://` ou `https://` sans identifiants, requête ni fragment, 300 caractères au plus, hôte sur le réseau privé (boucle locale, RFC 1918, lien local, `100.64/10`, `fc00::/7`, `fe80::/10`, `localhost`, nom sans point, `.local`, `.lan`, `.home.arpa`, `.internal`, `.localdomain`, `.intranet`) ; modèle de 1 à 64 caractères `A-Za-z0-9._-:/` ; activer exige les deux. Ce réglage est lu par le bot officiel (`GET /official-bot/ai`, pour `/ask` et `/recap ia` de Nex) et, depuis J58c, par les résumés de conversations du serveur (voir « Groupes inactifs, alertes de connexion et résumés de conversations (J58c) »). Depuis le second audit de J58-fix-c, un `PATCH` qui rend l’IA de l’instance disponible ou indisponible (depuis J65b : aussi un changement de moteur ou d’accord) émet `CHANNEL_SUMMARIES_UPDATE` pour chaque salon qui a des résumés non périmés (ils sont masqués, pas effacés, tant que l’IA est indisponible).

## Salons Conférence, modèles JSON, flux GitHub/RSS et Web Push (J35)

Nouveaux codes : 40070 auditeur d’une conférence, 40071 modèle invalide, 40072 adresse de flux refusée, 40073 plafond de flux, 40074 flux illisible, 40075 endpoint push refusé, 40076 clés push invalides. Nouveau plafond : 500 salons par serveur (`POST /guilds/{id}/channels` répond 400 au-delà).

### Salons Conférence

- `POST /guilds/{id}/channels` accepte `kind: "stage"`. Une conférence est stockée en salon vocal avec une ligne `stage_channels` et rendue `"stage"` partout ; elle n’a pas de limite d’utilisateurs.
- `GET /channels/{id}/stage` (membre qui voit le salon) → `{ guild_id, channel_id, topic, speakers: [id], listeners: [id], requests: [{ user_id, requested_at }] }` (`requested_at` en millisecondes Unix, demandes triées de la plus ancienne à la plus récente, 100 au plus).
- `PATCH /channels/{id}/stage` `{ topic }` : modérateur de scène (`MANAGE_CHANNELS` ou `MUTE_MEMBERS` sur le salon), 120 caractères au plus, blancs réduits ; renvoie l’état.
- `POST /channels/{id}/stage/request-speak` lève la main d’un auditeur présent (400 pour un orateur) ; `DELETE` la baisse.
- `POST /channels/{id}/stage/speakers/{user_id}` : un modérateur fait monter un membre présent (lui-même compris) ; la promotion est gardée dans `stage_speakers` tant que le salon n’a pas été vidé, et survit donc à une reconnexion.
- `DELETE /channels/{id}/stage/speakers/{user_id}` : un modérateur renvoie un orateur dans le public, ou chacun redescend lui-même. `DELETE /channels/{id}/stage/requests/{user_id}` : un modérateur refuse une demande (404 sans demande).
- 30 actions par minute et par compte ; 400 quand le membre visé n’est pas sur la scène, 403 sans le droit, 404 pour un salon qui n’est pas une conférence.
- `POST /voice/join` vers une conférence rend toujours `mode: "sfu"` (jamais de pair-à-pair, même sans SFU joignable : les clients passent alors par le relais). Rôle à l’arrivée : orateur pour un modérateur de scène ou un membre déjà promu, auditeur sinon.
- Un auditeur est muet côté serveur : son audio n’est routé ni par le SFU (`mute` de `SfuCommand::State`) ni par le relais ; `PATCH /voice/state` avec `self_stream`, `self_video`, `whisper_targets` ou `priority_speaking` lui répond 403 `40070` ; le soundboard lui répond 403 ; ses signaux pair-à-pair sont ignorés. Une redescente coupe aussi son partage d’écran, sa caméra et sa voix prioritaire. Déplacer un membre vers une conférence (`PATCH /guilds/{id}/voice-states/{user_id}` avec `channel_id`) est refusé (400).

### Modèles de serveur

- `GET /guilds/{id}/template` (`MANAGE_GUILD`, 10 par minute) → `{ format: "rcord_template_v1", exported_at, guild: { name, description?, everyone_permissions }, roles: [{ id, name, permissions, color, hoist, mentionable }], channels: [{ id, name, kind, parent_id?, position, topic?, slowmode_secs, user_limit, stage_topic?, overwrites?: [{ role_id, allow, deny }] }], automod_rules: [{ name, enabled, trigger_type, trigger_metadata, actions, exempt_role_ids?, exempt_channel_ids? }], automations: [{ name, enabled, trigger, actions, cooldown_secs }] }`. Seuls les salons que voit l’appelant y sont ; une règle ou une automatisation qui ne vise qu’un salon absent est laissée de côté.
- Les `id` sont des références locales au fichier (1 pour « tout le monde », puis les rôles par position croissante, puis les salons) : aucun identifiant du serveur d’origine, ni message, membre, bannissement, webhook, jeton, icône ou bannière. Les réglages propres à un membre et les automatisations sur réaction (liées à un message) ne sont pas exportés.
- `POST /guilds/from-template` (corps de 512 Kio au plus, sinon 413 ; 5 par 10 minutes) : le JSON est validé strictement (champ inconnu refusé, références de catégorie, de rôle et de salon résolues, catégories sans parent, alerte AutoMod vers un salon textuel, mêmes plafonds que le serveur : 500 salons, 249 rôles, 25 règles AutoMod, 25 automatisations, 50 exemptions par règle, réglages de salon limités aux permissions de salon, commandes slash uniques), sinon 400 `40071` avec la raison. Le serveur est créé en une transaction (nouveaux snowflakes, références remappées, identité des automatisations si besoin) pour l’appelant, qui en devient propriétaire, puis `GUILD_CREATE` ; `max_guilds_per_user` s’applique.

### Flux GitHub et RSS/Atom

- `GET /guilds/{id}/feeds`, `POST /guilds/{id}/feeds` `{ channel_id, url, github?: "releases" | "commits" }`, `PATCH /guilds/{id}/feeds/{feed_id}` `{ channel_id?, enabled? }`, `DELETE /guilds/{id}/feeds/{feed_id}`, `POST /guilds/{id}/feeds/{feed_id}/check` (6 par 5 minutes). Permission `MANAGE_WEBHOOKS` ou `MANAGE_GUILD` ; 20 changements par minute ; 10 flux par serveur (400 `40073`). Le salon cible est un salon texte du serveur : un forum ou un salon Médias est refusé (400), leurs messages passant par des publications. L’appelant doit voir le salon cible (400 sinon). Un flux posé dans un salon qu’il ne voit pas porte `channel_id: "0"` ; renvoyer `"0"` ne le déplace pas.
- Une adresse `https://github.com/propriétaire/dépôt[/…]` devient `…/releases.atom` (par défaut) ou `…/commits.atom` ; toute autre adresse est un flux RSS ou Atom.
- Garde SSRF (celle des aperçus de liens) : `https` seulement, sans identifiants, port 443, hôte public (boucle locale, RFC 1918, lien local dont `169.254.169.254`, IPv6 privée et adresses réservées refusées), résolution DNS vérifiée avant la connexion, adresse du pair revérifiée, trois redirections au plus, chacune revérifiée et en `https` (400 `40072` à la création, échec compté ensuite).
- À la création, le flux est lu une fois (titre, dernier article mémorisé : aucun article déjà paru n’est publié ; un flux encore vide publiera ses premiers articles) ; un échec de lecture répond 400 `40074` avec la raison.
- Relève : tâche de fond toutes les minutes, 5 flux dus par passage, chaque flux au plus toutes les 15 minutes ; requête conditionnelle (`If-None-Match`, `If-Modified-Since` : un 304 ne transfère aucun corps), délai de 8 secondes, réponse bornée à 512 Kio ; analyseur XML sans résolution d’entités (une DTD qui déclare des entités est refusée, une entité inconnue est ignorée), 50 articles lus, 3 publiés au plus par relève, du plus ancien au plus récent ; `last_item_id` avance après chaque article, un article refusé à la publication (AutoMod) est sauté sans être rejoué ; 10 échecs consécutifs désactivent le flux (`disabled: true`), `PATCH { enabled: true }` le réactive.
- Publication : auteur = identité des automatisations du serveur, `app.feed_id`, `app.author_name` (titre du flux), contenu vide et un embed (`title`, `description` en texte brut de 600 caractères au plus, `url` seulement en `https`, `color`, `footer.text` « FLUX · source · auteur »).
- `ChannelFeed` : `{ id, guild_id, channel_id, kind: "rss" | "github_releases" | "github_commits", source_url, normalized_url, title, last_checked_at, last_error, error_count, disabled, created_by, created_at }` ; `FeedCheck` : `{ posted, not_modified }`.

### Web Push

- `GET /push/vapid-public-key` → `{ public_key }` (base64url d’un point P-256 non compressé de 65 octets). La paire VAPID est créée au premier besoin et gardée dans `instance_vapid_keys`.
- `POST /push/subscribe` avec le corps de `PushSubscription.toJSON()` (`endpoint`, `keys.p256dh`, `keys.auth` ; `expirationTime` ignoré) → `{ subscriptions }` ; 10 par minute. `endpoint` : `https` public de 1024 caractères au plus, même garde SSRF que les flux (400 `40075`) ; clés valides (400 `40076`) ; un endpoint n’appartient qu’à un compte (403) ; l’abonnement est lié à la session qui l’enregistre (déconnexion ou révocation : plus aucun envoi, ligne purgée) ; 10 appareils par compte, le plus ancien est remplacé.
- `DELETE /push/subscribe` `{ endpoint }` → `{ subscriptions }` (404 inconnu) ; `POST /push/test` (3 par minute) → `{ subscriptions }` = nombre d’envois acceptés par les services push.
- Envoi : uniquement vers un compte qui n’a aucune connexion gateway ; message privé (contenu remplacé par « Message chiffré de bout en bout » dans une conversation secrète) ou message de salon, selon la règle de notification de l’interface (niveau du salon, du serveur ou global, sourdines, `@everyone` supprimé, Ne pas déranger sauf ami proche qui écrit directement, message silencieux jamais, auteur bloqué jamais).
- Mode streamer (J58-fix-a) : quand `ui.streamer_mode.enabled` du destinataire est vrai, `mute_notifications` supprime l’envoi ; `hide_personal` remplace le titre par « rcord » et le texte par « Nouveau message » (alerte de connexion d’un ami : « Un de vos amis vient de se connecter. »), le lien et `tag` restant les mêmes ; `mute_sounds` ajoute `silent: true`. Le voile de `hide_personal` est plus strict que le client, qui ne voile pas ses notifications locales (il n’y masque que les données personnelles de l’écran) : décision 6 de la section 8 d’`ETAT_PROJET.md`, à trancher. La détection automatique (partage d’écran, OBS) reste propre à chaque appareil et ne touche pas aux notifications poussées. `POST /push/test` n’est pas concerné.
- Charge utile chiffrée selon la RFC 8291 (`Content-Encoding: aes128gcm`, un enregistrement de 4096 octets), en-tête `Authorization: vapid t=<JWT ES256>, k=<clé publique>` (audience = origine de l’endpoint, validité 12 heures, `sub` = `https://RCORD_PUBLIC_HOST`), `TTL: 3600`, `Urgency: high` pour un ami proche en Ne pas déranger. Réponse 404 ou 410 : abonnement supprimé ; 5 échecs de suite : supprimé.
- Contenu déchiffré : `{ title, body, url: "/channels/{guild_id|@me}/{channel_id}/{message_id}", tag, vip?, silent? }` ; le service worker l’affiche (sans son quand `silent` est vrai) et ouvre `url` au clic.

### Préférences

- `UiPreferences.data_saver_mode` (faux par défaut) : réglé par `PATCH /users/@me/settings` `{ ui: { data_saver_mode } }`, diffusé par `USER_SETTINGS_UPDATE`.
- `UiPreferences.streamer_mode` (J58-fix-a, migration `0065_j58fixa_streamer_mode.sql`, colonne `streamer_mode` de `user_ui_preferences`, objet JSON de 256 octets au plus vérifié par `CHECK`) : `null` tant que le compte ne l’a jamais réglé, sinon `{ enabled, hide_invites, hide_personal, mute_notifications, mute_sounds }`, cinq booléens tous requis. `PATCH /users/@me/settings` `{ ui: { streamer_mode } }` remplace l’objet entier ; un champ manquant, inconnu (`auto_obs`, par exemple) ou d’un autre type répond 422 et ne change rien. Le changement est diffusé par `USER_SETTINGS_UPDATE` à toutes les sessions du compte et relu après F5. Les détections automatiques (« pendant un partage d’écran », « quand OBS est ouvert ») ne sont pas synchronisées : elles restent dans `localStorage` (`rcord.streamer`) de chaque appareil.

## Chat v2 : réponses, réactions, transfert, non-lu, autocollants et GIF (J37)

Nouveaux codes : 40077 transfert refusé depuis ou vers une conversation secrète (E2EE), 40078 autocollant d’un serveur dont l’auteur n’est pas membre. Nouveaux types d’audit : `sticker_create`, `sticker_update`, `sticker_delete`, `message_reactions_clear`. Migration `0037` : tables `guild_stickers`, `message_stickers`, `message_forwards` (avec déclencheurs qui les vident à la suppression définitive d’un message) et `user_gif_favorites`.

### Réponses avec ou sans mention

- `POST /channels/{id}/messages` et `POST /dms/{id}/messages` acceptent `mention_replied_user` (faux par défaut, comme l’API de Discord ; l’interface l’envoie à vrai tant que le bouton `@ON` du bandeau « Réponse à … » est allumé). Vrai avec `reply_to` : l’auteur du message cité est ajouté à `mentions` (dans une guilde s’il est membre et voit le salon, dans un message privé s’il en est destinataire), compte comme mention pour les non-lus, les notifications et le push. Jamais pour soi-même. Une modification du texte garde la mention de la réponse si elle avait été faite. Ignoré dans une conversation secrète.

### Réactions

- `GET /channels/{id}/messages/{id}/reactions` et `GET /dms/{id}/messages/{id}/reactions` → liste de `{ emoji, count, users }` (100 utilisateurs au plus par emoji), dans l’ordre des réactions du message ; 404 hors du salon ou de la conversation.
- `DELETE /channels/{id}/messages/{id}/reactions` (`MANAGE_MESSAGES`, 403 sinon ; refusé pendant une exclusion temporaire) retire toutes les réactions d’un message → `[]`, `MESSAGE_REACTION_REMOVE_ALL` aux membres qui voient le salon et une entrée `message_reactions_clear` au journal (cible : le message ; `changes` : `channel_id`, `reactions` retirées). Rien n’est émis si le message n’avait aucune réaction.
- `GET /users/@me/reactions/frequent` → `{ emojis }` : les trois emojis que l’utilisateur a le plus posés (salons et messages privés confondus, réactions encore présentes), complétés par 👍, ❤️ et 😂.

### Transfert

- `POST /channels/{id}/messages/{id}/forward` et `POST /dms/{id}/messages/{id}/forward`, corps `{ channel_id }` ou `{ dm_id }` (exactement un, 400 sinon) et `attachment_ids` (10 au plus et jamais plus que les fichiers de la source, 400 sinon : copies que le client a téléversées vers la destination). Un message éphémère (`expires_at`) ne se transfère pas (400). Le serveur relit le message source (accès en lecture exigé), refuse une source ou une destination chiffrée (400 `40077`), puis publie dans la destination par le chemin ordinaire de l’envoi (`SEND_MESSAGES`, `ATTACH_FILES` pour les fichiers, exclusion temporaire, mode lent, AutoMod, blocage, robots) un message au contenu vide qui porte `forwarded` : `kind` (`channel` ou `dm`), `guild_id`, `channel_id`, `message_id`, `author_id`, `author_name`, `author_bot` (présent et vrai si l’auteur est un robot), `content`, `attachment_count`. Le texte copié a ses jetons `<@id>` et `<@&id>` remplacés par des noms lisibles : un transfert ne mentionne jamais personne. Un jeton `<#id>` reste tel quel, dans un transfert comme dans une annonce suivie : le client écrit le nom du salon seulement s’il est visible de la personne qui lit, « #salon » sinon. Un texte copié avant cette règle garde les noms qu’il portait. Transférer un transfert garde la source d’origine. Réponse `{ message }` (salon) ou `{ dm_message }` (message privé). 10 transferts par minute.
- `GET /users/@me/forward-targets` → destinations où l’appelant peut écrire : ses conversations privées (Messages enregistrés en tête, `saved_notes: true` ; ni conversation secrète ni fil officiel) puis les salons texte où il a `VIEW_CHANNEL` et `SEND_MESSAGES` (`guild_id`, `guild_name`, `attach` si `ATTACH_FILES`), 500 au plus ; les serveurs où il est exclu temporairement sont omis ; 20 appels par minute.

### Marquer comme non lu

- `POST /channels/{id}/messages/{id}/unread` et `POST /dms/{id}/messages/{id}/unread` reculent le marqueur de lecture juste avant ce message (au message précédent du salon, hors fils ; 0 pour le premier) puis recomptent mentions et non-lus → l’état de lecture avec `manual: true`, aussi envoyé en `MESSAGE_ACK` à toutes les connexions de l’utilisateur. Un message de fil est refusé (400). Même seau que les acquittements.

### Autocollants de serveur

- `GET /guilds/{id}/stickers` (membre) et `GET /users/@me/stickers` (tous ceux des serveurs de l’appelant) → `Sticker` : `id`, `guild_id`, `name`, `tags`, `format` (`png`, `apng`, `webp`, `gif`), `width`, `height`, `size_bytes`, `creator_id`, `created_at`, `url`.
- `POST /guilds/{id}/stickers` (`MANAGE_GUILD`, refusé pendant une exclusion temporaire), `multipart/form-data` : `name` (2 à 30 lettres, chiffres, espaces, `-` ou `_`, unique dans la guilde sans tenir compte de la casse), `tags` (liste séparée par des virgules, dédoublonnée, 200 caractères au plus) et `file` (512 Kio au plus, 413 au-delà ; format reconnu à ses octets, un PNG portant un bloc `acTL` est un APNG ; image lisible de 1024 × 1024 au plus ; JPEG refusé). Le fichier est gardé tel quel (animation intacte) dans `<RCORD_DATA_DIR>/emojis/sticker-<id>.<png|webp|gif>`, donc sauvegardé, restauré, compté et purgé avec les emojis. 60 autocollants par guilde. Réponse 201, `GUILD_STICKERS_UPDATE` et `sticker_create` au journal. 10 changements par 10 minutes.
- `PATCH /guilds/{id}/stickers/{id}` (`MANAGE_GUILD`) `{ name?, tags? }` → l’autocollant, `GUILD_STICKERS_UPDATE`, `sticker_update`. `DELETE /guilds/{id}/stickers/{id}` (créateur ou `MANAGE_GUILD`) : fichier effacé, l’autocollant disparaît des messages qui le portaient, `GUILD_STICKERS_UPDATE`, `sticker_delete`.
- `GET /stickers/{id}.{png|webp|gif}` : public comme les emojis (`nosniff`, CSP des médias, cache), 404 si l’extension ne correspond pas au format.
- Envoi : `sticker_ids` (3 au plus, 400 au-delà) dans `POST /channels/{id}/messages` et `POST /dms/{id}/messages` ; même règle que les emojis personnalisés : l’auteur doit être membre du serveur de l’autocollant (400 `40078`). Un message peut ne contenir qu’un autocollant. Les messages portent `stickers` : `id`, `guild_id`, `name`, `format`, `url`.

### GIF

- `GET /gifs/search?q=` (64 caractères au plus ; 30 par minute) → `{ provider, results }`. Toujours : les GIF (`image/gif`, sans spoiler) partagés dans les salons que l’appelant voit et ses conversations privées, dont le nom de fichier contient `q` (les plus récents d’abord, doublons de nom et de taille écartés, 24 au plus) : `source: "instance"`, `attachment_id`, `url` signée. Si l’hôte a configuré un fournisseur (`RCORD_GIF_PROVIDER=giphy` et `RCORD_GIF_API_KEY` ; aucun par défaut), le serveur interroge GIPHY lui-même (`api.giphy.com/v1/gifs/search`, garde SSRF de `Outbound`, 1 Mio de réponse) et renvoie des résultats `source: "provider"` dont `url` et `preview_url` pointent vers `GET /gifs/media/{jeton}` : le navigateur ne contacte jamais le fournisseur, son adresse IP n’y est donc pas transmise. Sans fournisseur, rien ne sort de l’instance. Les conditions de GIPHY demandent que la recherche parte du client : le relais par le serveur est un choix de confidentialité à faire valider par l’hôte avec sa clé, jamais exécuté contre le vrai service.
- `GET /gifs/media/{jeton}` : jeton signé par le serveur (HMAC de l’adresse du média, hôtes `*.giphy.com` en `https` seulement) ; le serveur relaie le GIF (8 Mio au plus, en-tête GIF vérifié) avec `nosniff` et la CSP des médias ; 404 pour un jeton faux ou un fournisseur coupé.
- `GET /users/@me/gif-favorites` → favoris (`key`, `title`, `url` fraîchement signée ou relayée, `width`, `height`, `source`, `attachment_id` ou `media`, `added_at`, `available` : faux si le GIF n’est plus lisible par l’utilisateur ou si le fournisseur est coupé). `PUT /users/@me/gif-favorites` `{ attachment_id }` (GIF que l’appelant peut lire, 404 sinon) ou `{ media, title?, width?, height? }` (jeton issu de ce serveur, 400 sinon) → 201 et la liste, ou 200 s’il y était déjà ; 100 favoris au plus (400). `DELETE /users/@me/gif-favorites/{key}` → la liste. Chaque changement envoie `GIF_FAVORITES_UPDATE` à toutes les sessions de l’utilisateur. Le favori garde une référence durable (pièce jointe ou adresse du média), jamais une URL signée. Les favoris sont exportés (`gif_favorites` de l’export) et effacés avec le compte.
- Choisir un GIF : le client télécharge le GIF par son `url` puis le téléverse comme une pièce jointe ordinaire de la destination (quota et purge habituels) avant d’envoyer le message.

### Aperçus de liens

- Rappel (J18, inchangé) : un lien entouré de chevrons `<https://…>` n’est pas déroulé ; `PATCH …/messages/{id}` `{ suppress_embeds }` masque les aperçus d’un message, par son auteur ou par `MANAGE_MESSAGES`.

## Salons façon Discord, salons vocaux enrichis, règlement, aperçu par rôle et annonces suivies (J38)

Nouveaux codes : 40079 règlement du serveur non accepté (403), 40080 salon qui n’est pas un salon d’annonces (400), 40081 message déjà publié (400), 40082 trop de salons suivis (400). Migration `0038` : colonnes `channels.voice_status` (80 caractères au plus), `channels.is_temp_voice_generator`, `channels.is_announcement`, tables `temp_voice_channels`, `user_guild_channel_prefs`, `guild_screening`, `guild_screening_pending` (remplie par un déclencheur à l’arrivée d’un membre humain quand l’écran est actif), `channel_follows`, `announcement_publications`, colonne `message_app_data.follow_id`.

### Champs de salon

- `Channel` gagne `voice_status` (omis vide), `is_temp_voice_generator`, `temp_voice_owner_id` (salon temporaire) et `is_announcement` (omis à faux). Le statut vocal est retiré, comme le sujet, des `CHANNEL_UPDATE` et des listes vues par un membre qui ne voit pas le salon.
- `PATCH /channels/{id}` accepte `is_temp_voice_generator` (salon vocal permanent seulement, 400 sinon) et `is_announcement` (salon texte seulement, 400 sinon). Désactiver `is_announcement` supprime les suivis du salon. Le propriétaire d’un salon temporaire, sans `MANAGE_CHANNELS`, peut en changer le nom et la limite (403 avec le message `TEMP_OWNER_FIELDS` pour tout autre champ), en supprimer le salon et en régler les permissions (`PUT`, `DELETE /channels/{id}/overwrites/{target}`).

### Chat texte des salons vocaux

- Les messages, l’historique, les réactions, les épingles et `POST /channels/{id}/ack` fonctionnent sur un salon vocal (ou une conférence) avec les permissions de ce salon : `VIEW_CHANNEL` pour lire, `SEND_MESSAGES` pour écrire. Les fils restent réservés aux salons texte. Les états de lecture de `READY`, de `GET /read-states` et de `POST /guilds/{id}/ack` comprennent désormais les salons vocaux.

### Statut de salon vocal

- `PUT /channels/{id}/voice-status` `{ status }` (salon vocal, pas une conférence) : texte rogné, une ligne (U+2028 et U+2029 comptent comme des retours à la ligne), 64 caractères au plus depuis J60, sans caractère de contrôle ni marque de sens d’écriture (U+061C, U+200E, U+200F, U+202A à U+202E, U+2066 à U+2069) depuis l’audit 1 J60, avec au moins un caractère visible (un statut fait seulement d’espaces, de braille vide U+2800 et de caractères de format ou réservés que rien ne dessine, comme U+200B, U+FEFF, U+2065 ou U+FFF0, est refusé) depuis l’audit 2 J60 (400 sinon ; l’éditeur de l’interface fait les mêmes contrôles et dit pourquoi en français), passé par AutoMod (400 `40034` si une règle le bloque). Réservé à un participant connecté qui a `SPEAK`, au propriétaire du salon temporaire ou à qui a `MANAGE_CHANNELS` (403 sinon) ; refusé pendant une exclusion temporaire ou avant l’acceptation du règlement ; 20 par minute. Réponse et événement `VOICE_CHANNEL_STATUS_UPDATE` `{ guild_id, channel_id, status, user_id }` aux membres qui voient le salon. Le statut s’efface tout seul (même événement, `status` vide, sans `user_id`) quand le dernier participant part, et depuis J60 au balayage périodique s’il reste sur un salon permanent vide.

### Rejoindre pour créer

- `POST /voice/join` vers un salon `is_temp_voice_generator` crée un salon vocal temporaire « Vocal de <nom> » (même catégorie, même position, même limite, permissions du générateur recopiées, plus une autorisation du membre avec `VIEW_CHANNEL`, `CONNECT`, `SPEAK`, `STREAM`, `MOVE_MEMBERS` et `PRIORITY_SPEAKER`), annonce `CHANNEL_CREATE` puis `CHANNEL_PERMISSIONS_SYNC`, et y place directement l’appelant : la réponse et le jeton vocal portent l’identifiant du salon temporaire. Un membre qui possède déjà un salon temporaire dans le serveur y retourne au lieu d’en créer un second. Six créations par minute ; refusé au-delà de 500 salons.
- Le salon temporaire est supprimé (`CHANNEL_DELETE`, messages et fichiers compris) dès que le dernier participant le quitte, quelle que soit la cause (départ, déplacement, expulsion, déconnexion forcée), sauf une coupure de sa connexion gateway : il l’attend alors 60 secondes. Une minuterie de 15 secondes le supprime ensuite ; elle supprime aussi, après 30 secondes de grâce, les salons temporaires vides laissés par un redémarrage. Un salon temporaire n’entre jamais dans un modèle de serveur exporté.
- Dans son salon, le propriétaire peut déconnecter un membre qui n’a pas `MANAGE_CHANNELS` (`PATCH /guilds/{id}/voice-states/{user}` `{ disconnect: true }`) sans le rang de rôle habituel ; ni sourdine ni rendu muet (persistants à l’échelle du serveur).

### Écran de règlement

- `GET /guilds/{id}/screening` (membre) → `{ guild_id, enabled, description, rules, pending, updated_at? }`, `pending` indiquant si l’appelant doit encore accepter.
- `PUT /guilds/{id}/screening` (`MANAGE_GUILD`) `{ enabled, description?, rules }` : règles rognées, vides retirées, 16 au plus de 300 caractères, description de 300 caractères, au moins une règle pour activer (400 sinon) ; 10 par minute. Émet `GUILD_SCREENING_UPDATE` (sans `pending`) au serveur. Désactiver l’écran libère tous les membres en attente (`MEMBER_SCREENING_UPDATE` `pending: false` à chacun).
- Seuls les humains arrivés pendant que l’écran est actif sont en attente : ni le propriétaire, ni les membres déjà présents, ni les robots, ni le compte système, ni les identités d’automatisation. Un membre qui part puis revient repasse en attente.
- `POST /guilds/{id}/screening/accept` (membre) lève l’attente et émet `MEMBER_SCREENING_UPDATE` `{ guild_id, user_id, pending: false }` aux sessions de l’appelant.
- Le propriétaire n’est jamais en attente : le déclencheur l’exclut à l’arrivée, `PUT /guilds/{id}/owner` libère un successeur en attente (`MEMBER_SCREENING_UPDATE` `pending: false`), et `pending`, `READY.screening_pending` et `GUILD_CREATE.screening_pending` ne le comptent jamais.
- Tant qu’il est en attente, le membre reçoit 403 `40079` sur l’envoi de messages (salons, fils, forums, transferts), les réactions, l’entrée vocale et toutes les actions déjà refusées pendant une exclusion temporaire. `READY.screening_pending` liste ses serveurs en attente et `GUILD_CREATE.screening_pending` vaut vrai à l’arrivée.

### Aperçu par rôle

- `GET /guilds/{id}/roles/{role_id}/preview` (`MANAGE_GUILD`, 60 par minute) → `{ guild_id, role_id, role_name, permissions, channels: [{ channel_id, permissions }] }` : permissions effectives d’un membre fictif qui n’aurait que `@everyone` et ce rôle (`role_id` égal au serveur pour `@everyone` seul), réglages de catégorie et de salon appliqués, sans raccourci de propriétaire ni réglage de membre. Les vraies permissions ne changent pas ; 404 pour un rôle inconnu.

### Masquer les salons en sourdine

- `PUT /users/@me/guilds/{id}/channel-prefs` `{ hide_muted_channels }` (membre, 30 par minute) → `{ guild_id, hide_muted_channels }`, `USER_GUILD_SETTINGS_UPDATE` vers les sessions de l’appelant. `READY.hidden_muted_guilds` liste les serveurs concernés (membre seulement).

### Salons d’annonces suivis

- `GET /channels/{id}/follow-targets` (salon d’annonces visible) → salons texte, dans les serveurs où l’appelant a `MANAGE_WEBHOOKS` (les autres serveurs sont sautés), où il a aussi `VIEW_CHANNEL` (`{ guild_id, guild_name, channel_id, channel_name, followed }`, 100 au plus) ; 20 appels par minute.
- `POST /channels/{id}/followers` `{ target_channel_id }` : l’appelant voit le salon d’annonces et a `MANAGE_WEBHOOKS` dans le salon cible → `ChannelFollow` `{ id, source_guild_id, source_guild_name, source_channel_id, source_channel_name, target_guild_id, target_channel_id, target_channel_name, created_by, created_at }` ; un suivi existant est rendu tel quel ; 50 suivis par salon et 25 par serveur cible (400 `40082`) ; 10 par minute.
- `GET /guilds/{id}/follows` (`MANAGE_WEBHOOKS`) liste les suivis qui arrivent dans le serveur ; `DELETE /channel-follows/{id}` (`MANAGE_WEBHOOKS` du serveur cible) les retire.
- `POST /channels/{id}/messages/{id}/crosspost` (auteur avec `SEND_MESSAGES`, ou `MANAGE_MESSAGES`) publie un message d’un salon d’annonces : chaque salon suiveur reçoit un message de l’identité d’automatisation de son serveur, nommé « <serveur> #<salon> » (`app.follow_id`, `app.author_name`), qui porte l’encadré `forwarded` du message d’origine (mentions neutralisées, sans les fichiers) ; l’AutoMod du serveur cible examine le texte relayé et un relais refusé est sauté (non compté dans `delivered`). Réponse `{ message_id, delivered }` ; `MESSAGE_CROSSPOSTED` `{ guild_id, channel_id, message_id }` au salon d’origine et `Message.crossposted` vrai ensuite. 400 `40081` pour un message déjà publié, 400 pour un message relayé (pas de boucle), un message de fil ou éphémère ; 10 par minute.

## Suppression de bruit locale, qualité réseau, aperçu des directs, raccourcis personnalisés et invitations vocales (J39)

Nouveaux codes : 40083 aperçu publié sans partage d’écran dans un salon vocal de serveur (400), 40084 membre qu’on ne peut pas inviter au vocal (403), 40085 deux raccourcis actifs sur la même combinaison (400). Migration `0039` : table `user_keybinds` (une liste JSON par utilisateur, 16 Kio au plus, effacée avec le compte et reprise dans l’export sous `keybinds`). Les aperçus de direct ne touchent ni la base ni le disque.

### Aperçu miniature d’un partage d’écran

- `POST /voice/stream-preview` : corps brut, une image JPEG ou WebP reconnue à ses premiers octets (400 sinon), 25 Kio au plus (413 code 40013 au-delà ; la couche HTTP coupe à 100 Kio). Réservé à qui partage son écran (`self_stream`) dans un salon vocal ou une conférence de serveur (400 `40083` sinon, y compris dans un appel privé ; 400 dans un appel chiffré, dont le serveur ne doit pas voir l’écran) et y garde `CONNECT` et `STREAM` (403 sinon). Une image par période de 10 secondes et par salon (429 sinon, le client publie toutes les 15 secondes), 12 envois par minute. Réponse : `{ channel_id, user_id, bytes, captured_at, next_after_secs }`.
- L’image est gardée en mémoire seulement (une par membre, 512 au plus, la plus ancienne cède sa place), oubliée 60 secondes après sa capture, dès qu’un lecteur constate que le membre ne partage plus son écran dans ce salon, et par la minuterie de 15 secondes du serveur ; un redémarrage les efface toutes.
- `GET /channels/{id}/stream-previews/{user_id}` : l’image, avec `Content-Type` d’origine, `Cache-Control: private, no-store` et `x-rcord-captured-at` (secondes Unix, exposé en CORS). Il faut voir le salon et pouvoir s’y connecter (`VIEW_CHANNEL` et `CONNECT`, 403 sinon ; 404 pour un non-membre ou un salon qui n’est pas vocal) ; 404 quand le membre ne partage pas son écran dans ce salon ou n’a pas encore d’aperçu. 240 lectures par minute.

### Invitation vocale

- `POST /voice/invite` `{ user_id }` : l’appelant doit être assis dans un salon vocal (ou une conférence) de serveur (400 sinon), y garder `CONNECT`, ne pas être exclu temporairement ni en attente du règlement. La cible doit être une personne (ni soi, ni un robot, ni le compte système), sans blocage dans un sens ou dans l’autre, membre de ce serveur avec `VIEW_CHANNEL` et `CONNECT` sur le salon : sinon 403 `40084`, une seule réponse pour tous ces cas afin de ne rien révéler. 400 si elle est déjà dans le salon. 10 invitations par minute et une seule par destinataire toutes les 30 secondes (429).
- Réponse : la charge envoyée, `{ id, from, guild_id, guild_name, channel_id, channel_name, created_at, expires_at }` (`from` est l’utilisateur public, `expires_at` deux minutes après), et l’événement `VOICE_INVITE_CREATE` part vers toutes les connexions de la cible. Rien n’est stocké : l’invitation n’existe que dans cet événement.

### Raccourcis personnalisés

- `GET /users/@me/keybinds` : `{ keybinds, updated_at }` (`updated_at` nul tant que rien n’a été enregistré).
- `PUT /users/@me/keybinds` `{ keybinds }` remplace la liste entière (50 au plus). Un raccourci : `id` (1 à 32 lettres, chiffres, `-` ou `_`, unique), `action` (`toggle-mute`, `toggle-deafen`, `push-to-talk`, `toggle-priority`, `soundboard`, `toggle-camera`, `save-clip` depuis J61b ; 422 pour une autre valeur), `combo`, `enabled` (vrai par défaut), `global` (faux par défaut), `sound` (obligatoire pour `soundboard` et interdit ailleurs : clé d’un son intégré ou identifiant décimal d’un son de serveur). `combo` s’écrit `Ctrl`, `Alt`, `Shift`, `Meta` (au plus une fois chacun) puis une touche : un caractère, un nom de touche `KeyboardEvent.code` (`F8`, `Numpad1`…) ou `Mouse3`, `Mouse4`, `Mouse5` ; le serveur le remet dans l’ordre canonique (`Shift+Ctrl+m` devient `Ctrl+Shift+M`). Un bouton de souris ne peut pas être `global` (400). Deux raccourcis actifs sur la même combinaison : 400 `40085`. 30 enregistrements par minute. Réponse : la liste enregistrée, aussi envoyée par `USER_KEYBINDS_UPDATE` à toutes les connexions de l’utilisateur ; `updated_at` avance toujours.

## Profils complets, comptes liés, médias animés, surnoms d’amis et comptes multiples (J36)

### Profil complet

- `GET /users/{id}` (et `/users/{id}/profile`) accepte `?guild_id=` et ajoute, pour un profil visible en entier (soi, ami, membre d’un serveur commun, compte système), `details` : `{ pronouns, theme: { primary, accent } | null, avatar_decoration, showcase_games, connections, badges, ranked_badges, hide_activity_badges?, created_at, guild_joined_at?, recent_activities, friend_nickname? }`. `details` manque dans une carte d’auteur réduite.
- `created_at` : inscription du compte (secondes Unix) ; `guild_joined_at` : arrivée de la cible sur `guild_id`, donnée seulement si l’appelant et la cible en sont membres.
- `badges` : `system` (compte officiel), `official` (bot officiel de l’instance), `bot`, `founder` (premier compte humain de l’instance, J55), `instance_admin` (administrateur de l’instance, J55), `guild_moderator` (profil demandé avec `?guild_id=` d’un serveur où la personne peut exclure, bannir, mettre en sourdine ou gérer les messages, J55), `guild_supporter` (profil demandé avec `?guild_id=` d’un serveur que la personne soutient, J64b), `active_developer` (au moins une application créée au Portail Développeur), `pioneer` (compte humain créé dans les 90 jours qui suivent le premier compte de l’instance, J55), `long_time_member` (compte de plus de 365 jours, ni robot ni compte système ; toujours émis pour les anciens clients). Les valeurs sont dans cet ordre ; un client ignore une valeur inconnue.
- `ranked_badges` (J55) : liste de `{ kind, tier, value }` pour les comptes humains. `kind` : `seniority` (`value` en jours ; paliers 91, 182, 365, 730), `voice_hours`, `stream_hours`, `game_hours` (`value` en heures entières ; paliers 1, 10, 50, 200), `game_wins` (victoires en mini-jeux des serveurs qui gardent leurs statistiques ; paliers 1, 10, 50, 200). `tier` : `bronze`, `silver`, `gold`, `platinum` ; seul le palier atteint le plus haut est listé. Le temps est mesuré par le serveur à partir de ses registres (vocal ou appel avec au moins un autre humain et casque actif ; diffusion dans les mêmes conditions ; siège de joueur connecté dans une partie en cours), écrit par lots toutes les 60 s et à l’arrêt propre, jamais à partir d’un total envoyé par un client ; les bots et le compte système ne cumulent rien. Quand la personne masque ses badges d’activité, les autres ne reçoivent que `seniority`.
- `hide_activity_badges` (J55) : présent seulement dans le profil de l’appelant ; vrai quand ses badges d’activité sont masqués aux autres.
- `connections` : depuis J46b, `[PublicConnection]` (`{ id, provider, name, profile_url, verified: true, metadata? }`), seulement celles dont `show_on_profile` est vrai, même pour soi ; `metadata` n’apparaît que si `show_metadata` est vrai et qu’il y a quelque chose à montrer ; `recent_activities` : les 10 dernières activités terminées `{ kind: "playing" | "listening" | "watching" | "streaming", name, details?, started_at, ended_at }` (secondes), les plus récentes d’abord ; un ami et soi les voient toutes, un membre d’un serveur commun seulement celles partagées dans les serveurs (`activities_in_guilds`) ; `friend_nickname` : surnom donné par l’appelant, jamais celui d’un autre.
- `GET /users/@me/profile` → `ProfileDetails` de l’appelant (comptes masqués compris) ; `PATCH /users/@me/profile` `{ pronouns?, theme?, avatar_decoration?, profile_effect?, nameplate?, showcase_games?, hide_activity_badges? }` (catalogues de J55-HS-b ci-dessous) (`null` efface ; `hide_activity_badges` est un booléen, J55) → `ProfileDetails`. 400 sans aucun champ, pour des pronoms de plus de 40 caractères ou avec un caractère de contrôle, une couleur au-delà de `0xFFFFFF`, une décoration hors `aurora`, `ember`, `frost`, `neon`, `sakura`, `gold`, plus de 5 jeux (après retrait des vides et des doublons sans tenir compte de la casse) ou un jeu de plus de 64 caractères ; 20 changements par minute.
- Notes privées : route inchangée (`PUT /users/{id}/note`, 256 caractères, une note par paire propriétaire et cible, jamais montrée à la cible ni à un tiers) ; l’interface l’enregistre seule 800 ms après la dernière frappe et à la sortie du champ.

### Personnalisation du profil et recadrage (J55-HS-b)

- Catalogues du serveur, seules valeurs admises (400 sinon, URL comprises) : décorations `aurora`, `ember`, `frost`, `neon`, `sakura`, `gold`, `stellar`, `ocean`, `wings`, `ivy`, `nebula`, `crest`, `dragon`, `seraph`, `amethyst`, `blaze`, `storm`, `bloom`, `kitsune`, `arcade`, puis depuis J56 `orbit`, `laurel`, `pixel`, `crystal`, `cat`, `constellation` ; effets `borealis`, `starfall`, `embers`, `crystals`, `spectral`, `golden_mist`, `petals`, `bubbles`, `fireflies`, puis depuis J56 `drizzle`, `confetti`, `retro_grid` ; plaques `dusk`, `lagoon`, `forest`, `ember`, `aurora`, `sakura`, `cosmos`, `slate`, `circuit`, `koi`, `peaks`, `meadow`. Un identifiant publié n’est jamais renommé ni retiré. Les fichiers sont servis par l’instance sous `/assets/cosmetics/{decorations,effects,nameplates}/{id}.svg` (variante fixe `{id}.still.svg` pour les décorations et les effets) ; aucune URL externe n’est jamais stockée ni renvoyée.
- `PATCH /users/@me/profile` accepte aussi `profile_effect` et `nameplate` (`null` efface). `theme` vaut `{ primary, accent }`, chaque couleur en `#RRGGBB` ou en entier de 0 à 16 777 215 ; `ProfileDetails` renvoie des entiers et ajoute `profile_effect?` et `nameplate?`. Un changement de cosmétique émet `USER_UPDATE` avec `cosmetics`.
- `User.cosmetics` : `{ theme?, avatar_decoration?, profile_effect?, nameplate? }`, présent (vide compris) dans les listes de membres, dans `USER_UPDATE`, dans `GET` et `PATCH /users/@me` et dans le profil d’un ami (`GET /users/{id}`) ; un objet vide signifie « rien », son absence signifie « non transmis ». Il ne porte que les choix globaux.
- `PATCH /guilds/{id}/members/@me` accepte `theme`, `avatar_decoration`, `profile_effect` et `nameplate` (`null` efface la surcharge : le profil principal s’applique). `GuildMemberProfile` les renvoie quand ils sont posés et `GUILD_MEMBER_PROFILE_UPDATE` les diffuse.
- Recadrage : `POST /users/@me/avatar`, `POST /users/@me/banner` et `POST /guilds/{id}/members/@me/avatar` acceptent, à côté de `file`, les champs `crop_x`, `crop_y`, `crop_w`, `crop_h` (nombres de 0 à 1, rectangle non vide dans l’image une fois tournée, 32 octets au plus chacun, les quatre ensemble) et `rotation` (`0`, `90`, `180` ou `270`, sens horaire, appliquée avant le rectangle) ; 8 champs en plus de `file` au plus. Le serveur recadre chaque image d’une animation dans `spawn_blocking`. Une image fixe d’avatar sort en 512 × 512, une animation en 256 × 256 ; une bannière reste dans 960 × 540 (960 × 384 pour le 5:2 de l’éditeur). Limites de taille, octets magiques et retrait des métadonnées inchangés.
- Rôles depuis la carte : `PUT`/`DELETE /guilds/{id}/members/{user_id}/roles/{role_id}` refusent, en plus des règles de J5, un rôle géré par une application (code `40097`), à l’ajout, un rôle portant une permission que l’acteur n’a pas (sauf administrateur) et, pour un humain ciblé autre que soi, un membre de rang égal ou supérieur ; le propriétaire passe outre.

### Comptes liés (retirés en J46b)

- La saisie manuelle de J36 (`PUT /users/@me/connections/{provider}` avec `display_name` et `url` libres) n’existe plus : `PUT` répond 405 et la migration `0043` a effacé les anciennes lignes, jamais vérifiées. Voir « Connexions vérifiées (J46b) ».

### Surnoms d’amis

- `PUT /users/@me/relationships/{user_id}/nickname` `{ nickname }` (`null` ou vide efface) → `{ user_id, nickname }` ; 404 hors amitié, 400 au-delà de 32 caractères ou avec un caractère de contrôle ; 30 par minute. Le surnom est rangé sur la relation de l’appelant (`relationships.friend_nickname`), `GET /friends` le renvoie dans `nickname`, et il disparaît quand l’amitié cesse (blocage ou retrait). Émet `FRIEND_NICKNAME_UPDATE` vers les seules sessions de l’appelant.

### Activité récente

- Le serveur garde en mémoire le début de chaque activité (hors `custom`) par session et l’écrit dans `user_activity_history` quand elle est remplacée ou retirée (`PUT /users/@me/status`, opcode 3), quand la session se déconnecte ou quand le compte passe Invisible (y compris par `/afk`) ; un `started_at` fourni par le client sert de début. 10 lignes par compte au plus. Une activité encore en cours lors d’un arrêt du serveur est perdue.

### Avatars et bannières animés

- Un WebP animé (avatar global, avatar de serveur, bannière de profil ou de serveur, icône, emoji) garde désormais toutes ses images : elles sont recomposées et réécrites en GIF animé (`…_gif`), avec leurs délais et leur nombre de boucles ; l’image fixe reste la première. Avant J36, seul le GIF gardait son animation.
- Chaque envoi crée une adresse neuve (`/api/v1/avatars/[a_]propriétaire_jeton`, servie `immutable`) et supprime l’ancien fichier : un changement se voit partout sans vider de cache. `USER_UPDATE` part aussi vers les correspondants de messages privés qui ne sont ni amis ni membres d’un serveur commun.

### Comptes multiples sur un appareil

- `POST /auth/refresh` accepte `user_id` : le jeton présenté (corps, sinon cookie `rcord_refresh_<user_id>`, sinon cookie `rcord_refresh`) doit appartenir à ce compte ; sinon 403 `40067` sans consommer le jeton, et seul le cookie du compte demandé est effacé (le cookie général reste).
- Connexion, inscription et rafraîchissement posent deux cookies HttpOnly, SameSite=Strict, de chemin `/api/v1/auth` : `rcord_refresh` (compte courant) et `rcord_refresh_<user_id>` ; la déconnexion efface les deux. L’interface envoie toujours `user_id` du compte actif.
- L’interface mémorise jusqu’à 5 comptes par serveur (`rcord.accounts` dans `localStorage`, sans jeton de rafraîchissement quand elle est servie par le serveur, avec dans l’application de bureau). Basculer rafraîchit d’abord le compte choisi (échec : on reste sur le compte actif), puis ferme la connexion gateway de l’ancien compte sans révoquer sa session et ouvre celle du nouveau ; les autres onglets se rechargent sur le compte choisi. Retirer un compte ferme sa session sur l’appareil.

## Compte officiel v2 et horodatages dynamiques (J34)

Deuxième jalon numéroté J34 par sa consigne (après le durcissement de la sécurité ci-dessous). Il ajoutait aussi des routes d’absence, de statistiques et de résumé, retirées en J51d-2 (voir la fin de cette section) ; leur code `40069` est retiré avec eux.

### Horodatages dynamiques

- Un message peut contenir `<t:SECONDES>` ou `<t:SECONDES:STYLE>` (secondes Unix entières, ±8,64 × 10¹² au plus) avec `STYLE` parmi `t`, `T`, `d`, `D`, `f` (défaut), `F`, `R`. Le serveur le stocke et le diffuse tel quel ; seul le client le rend, dans la langue et le fuseau du lecteur (`R` : relatif rafraîchi chaque minute). Un jeton hors bornes ou d’un style inconnu reste du texte.

### Absence, statistiques et résumé (retirés en J51d-2)

- `GET`, `PUT` et `DELETE /users/@me/afk`, `GET` et `DELETE /users/@me/afk/mentions`, `GET /users/@me/stats`, `GET /channels/{channel_id}/echo-stats`, `GET /guilds/{guild_id}/echo-stats`, `POST /companion/ask` et `POST /companion/recap` répondent 404 depuis J51d-2. Ces fonctions sont celles de Nex, le bot officiel : `/afk`, `/stats`, `/recap`, `/ask` (voir `bots/nex-rcord/README.md`). Les événements `AFK_NOTICE` et `AFK_RETURN` sont retirés du gateway.

### Cartes du fil officiel

- Un message du compte `rcord` peut porter `system_card` (absent sinon) : `{ kind: "login_alert", session_id, state: "pending" | "acknowledged" | "revoked" }`, `{ kind: "health_report", report }` ou `{ kind: "changelog", version, previous_version }`. `system_notice_kind` reste dans ses quatre valeurs (`security` pour une alerte de connexion, `announcement` pour le rapport et les notes de version).
- `POST /system/notices/{message_id}/acknowledge` : passe une alerte de connexion `pending` à `acknowledged` (sans effet sinon) ; `POST /system/notices/{message_id}/revoke-session` : révoque la session visée (si elle vit encore, avec `SESSIONS_REVOKED`) et passe l’alerte à `revoked`. Réponse `{ dm_id, message_id, card, signed_out }` (`signed_out` vrai si la session révoquée est celle de l’appel) et `SYSTEM_CARD_UPDATE` vers les sessions du titulaire. 404 pour un message sans alerte de connexion, 403 pour l’alerte d’un autre compte ; 20 actions par minute.
- `GET /system/changelog?since=VERSION` → `{ current_version, entries: [{ version, date, highlights }] }` : entrées de `CHANGELOG_APP.json` postérieures à `since` et jusqu’à la version du serveur, de la plus récente à la plus ancienne.
- Notes de version : à chaque `Identify` d’un compte humain, le serveur compare `CARGO_PKG_VERSION` à `last_seen_server_version` ; une montée de version dépose une seule carte `changelog` (préférence des annonces générales respectée), la première version vue et un retour arrière sont seulement enregistrés.

### Rapport de santé

- `GET /admin/health-report` → `{ enabled, interval_days, last_sent_at }` ; `PATCH /admin/health-report` `{ enabled?, interval_days? }` (1 à 30 jours, 7 par défaut ; activer démarre l’horloge) ; administrateur prêt, sans sudo.
- `POST /admin/health-report/send` (3 par minute) → `{ recipients, report }` avec `report` = `{ generated_at, window_days, since, disk_free_bytes, disk_total_bytes, database_bytes, media_bytes, new_accounts, active_sessions, server_errors }` : espace du volume de `RCORD_DATA_DIR`, base et journal WAL, fichiers de médias, comptes créés en 7 jours, sessions actives, réponses 500 depuis le dernier rapport (compteur remis à zéro). Le rapport part dans le fil officiel de chaque administrateur actif et listé. `rcord-cli admin health-report` fait de même depuis la base ; la boucle de maintenance l’envoie quand la fréquence est échue.

## Durcissement de la sécurité, modale de création, Découvrir et champs unifiés (J34)

Le modèle complet et le déploiement durci sont décrits dans `SECURITY.md` à la racine du dépôt. Nouveaux codes : 40057 `ADMIN_2FA_REQUIRED`, 40058 `SUDO_REQUIRED`, 40059 `ADMIN_NOT_ALLOWLISTED`, 40060 champ privilégié, 40061 identifiants invalides, 40062 mot de passe trop faible, 40063 quota de stockage, 40064 compte verrouillé, 40065 mode d’inscription fixé par l’hôte, 40066 origine refusée, 40067 jeton de rafraîchissement refusé, 40068 serveur absent de Découvrir, 50004 hachage saturé.

### Sessions : accès et rafraîchissement

- `POST /auth/register` et `POST /auth/login` répondent `{ token, user, device_token, refresh_token, expires_at, refresh_expires_at }` et posent le cookie `rcord_refresh` (`HttpOnly; SameSite=Strict; Path=/api/v1/auth; Max-Age`, `Secure` en HTTPS). `token` est le jeton d’accès, valable `RCORD_ACCESS_TOKEN_TTL_SECS` (3600 par défaut) ; `expires_at` est son échéance Unix ; `refresh_expires_at` celle de la session.
- `POST /auth/refresh` avec `{ "refresh_token": "…" }` ou `{}` et le cookie : 200 avec le même corps et un nouveau cookie ; 403 `code` 40067 et cookie effacé pour un jeton inconnu, expiré, mal formé ou d’une session close. Un jeton déjà consommé révoque toute la session (famille), émet `SESSIONS_REVOKED` et une alerte `security` dans le fil officiel, puis répond 40067.
- `POST /auth/logout` efface aussi le cookie. Avec un jeton d’accès expiré, il répond 401 et ne ferme rien : le client renouvelle la session une fois, puis la ferme. Si le serveur ne répond pas, le client web le dit, garde l’identifiant du compte dans `rcord.signOuts` (aucun jeton) et ferme la session dès que le serveur répond, toutes les 30 secondes ou à la visite suivante. Le cookie n’est effacé par `/auth/refresh` que sur un refus `40067` (jamais sur une erreur passagère) ; la route a son propre seau par adresse (120, deux de plus par seconde).
- Une connexion qui ferait dépasser 10 sessions actives révoque la plus ancienne. `POST /auth/totp/disable` révoque désormais les autres sessions, comme l’activation et le changement de mot de passe.
- Un jeton d’accès expiré répond 401 `code` 40001 : l’interface appelle `/auth/refresh` une fois (verrou `navigator.locks` partagé entre onglets), puis rejoue la requête ; elle rafraîchit aussi deux minutes avant l’échéance et quand le gateway refuse la session. Un rafraîchissement refusé (401 ou 403) ferme la session ; une erreur passagère la garde (requête signalée « serveur injoignable », nouvel essai). Le relais média relit le jeton courant à chaque reconnexion.

### Connexion, inscription et mots de passe

- Connexion refusée : toujours 401 `{"code":40061,"message":"Identifiants invalides"}` (compte inconnu, mauvais mot de passe, compte robot), hachage factice pour un nom inconnu. Compte système : 403 `40054` inchangé ; compte désactivé : 403 après un mot de passe juste.
- Verrouillage : après 5 échecs consécutifs du nom (ou de l’appareil connu), mot de passe faux ou, mot de passe juste, code de double authentification faux (`40012`), 429 `code` 40064 et `Retry-After` pendant 30 s, puis le double à chaque nouvel échec, 15 minutes au plus ; le bon mot de passe est lui aussi refusé pendant le délai. Ce comportement remplace celui de J15 (« le bon mot de passe n’est jamais refusé »). Alerte `security` au cinquième échec.
- Mot de passe : 12 à 128 caractères, ni courant, ni répétitif, ni le nom d’utilisateur (400 `code` 40062, `message` précis). S’applique à l’inscription, à `POST /auth/password` et à `POST /admin/users/{id}/password`.
- `RegisterRequest` refuse les champs inconnus (422).
- Saturation d’Argon2 : 503 `code` 50004 et `Retry-After: 2`.

### Mode sudo

- `POST /auth/sudo` avec `{ "password": "…" }` ou `{ "totp_code": "123456" }` (code TOTP ou de secours) : 200 `{ "sudo_until": <unix> }`, valable 600 s sur la session courante ; 403 `code` 40061 pour une preuve fausse (jamais 401, pour ne pas fermer la session côté client), 429 `40064` après 5 échecs. `GET /auth/sudo` : `{ "sudo_until": <unix> | null }`.
- Exigent une fenêtre sudo (sinon 403 `40058`) : `PATCH /admin/settings`, `PUT /admin/privacy`, `PATCH /admin/users/{id}`, `POST /admin/users/{id}/password`, `POST /admin/users/{id}/revoke-sessions`, `DELETE /admin/guilds/{id}`, `POST /admin/purge`, `PATCH /admin/instance-ai`, `POST /admin/system-announcements` sans `target_user_id`.
- Acceptent la fenêtre sudo à la place du mot de passe dans le corps (champ vide ou absent) : `POST /auth/password` (`current_password`), `DELETE /users/@me` (`password`), `POST /auth/totp/disable` et `POST /auth/totp/backup-codes` (`password`, le code TOTP restant obligatoire).

### Administration

- Toutes les routes `/admin/…` exigent un administrateur prêt : compte marqué en base, présent dans `RCORD_ADMIN_ALLOWLIST` si elle est posée (sinon 403 `40059`), double authentification activée (sinon 403 `40057`, `message` commençant par `ADMIN_2FA_REQUIRED`).
- `AdminUserPatch` n’a plus `is_instance_admin` et refuse les champs inconnus ; un corps qui contient `is_admin`, `is_instance_admin`, `is_system` ou `system` au premier niveau est refusé en 403 `40060` sur toute route `/api/v1`.
- `GET /admin/overview` ajoute `registration_locked` et `admin_allowlist` ; `registration_mode` y est le mode effectif. `GET /admin/settings` renvoie le mode effectif ; `PATCH /admin/settings` avec `registration_mode` répond 403 `40065` quand `RCORD_REGISTRATION_MODE` est posé.
- `GET /admin/security-log` : les 200 dernières entrées `{ id, created_at, user_id, ip_addr, user_agent, method, route, status, outcome, detail }`, `outcome` valant `allowed`, `denied` ou `host`.
- `READY.user.is_instance_admin` et `GET /users/@me/account` → `is_instance_admin` tiennent compte de la liste blanche (pas de la 2FA, pour que l’interface puisse afficher l’écran d’activation).

### Instance et inscriptions

- `GET /instance` ajoute `registration_locked` (mode fixé par `RCORD_REGISTRATION_MODE`) et `password_min_chars` (12) ; `registration_mode` y est le mode effectif.
- Variables lues au démarrage hors de `Config` : `RCORD_ENV` (`production` ou `development`), `RCORD_ADMIN_ALLOWLIST`, `RCORD_REGISTRATION_MODE`, `RCORD_ACCESS_TOKEN_TTL_SECS`. Une valeur mal écrite, ou un secret faible hors de la boucle locale ou en production, empêche le démarrage.

### Quotas

- Les envois d’avatar, de bannière, d’avatar par serveur, d’icône ou de bannière de serveur, d’icône de groupe et d’avatar d’application comptent dans le quota du compte payeur (le propriétaire pour un serveur, une application ou un groupe) et dans le quota de l’instance ; dépassement : 413 `code` 40063. Une image distante d’application ou de webhook n’est plus téléchargée quand le quota de l’instance est atteint (413 `40063`).

### Création de serveur par modèle

- `POST /guilds` accepte `template` : `gaming`, `friends`, `study_group` ou `school_club` (valeur inconnue : 422). Le serveur crée dans la même transaction les catégories et salons du modèle (par exemple, pour `gaming` : « Informations » avec `bienvenue` et `annonces`, « Discussions » avec `général`, `clips-et-captures` et `recherche-de-joueurs`, « Vocal » avec « Salon de jeu » et « Stream ») à la place de `general` et `General`.

### Découvrir

- `GET /guilds/{id}/discovery` et `PATCH /guilds/{id}/discovery` (`MANAGE_GUILD`, 404 pour un non-membre) : `{ is_discoverable, category, description, verified }`, désactivé par défaut. `category` vaut `gaming`, `music`, `entertainment`, `science_tech`, `education`, `student_hubs` (« Pôles étudiants », depuis J42) ou `null` ; `description` 300 caractères au plus. Rendre public sans catégorie : 400. Champs inconnus, `verified` compris : 422 (`verified` se lit seulement). Depuis la migration `0041`, la catégorie est rangée dans `guilds.discover_topic` (l’ancienne colonne `discover_category` est vidée et n’est plus lue).
- `GET /guilds/discover?category=&q=` (session requise, 60 requêtes par minute, seau partagé avec `GET /applications/discover`) : 48 serveurs publics au plus, les vérifiés d’abord puis par nombre de membres, `[{ id, name, description, category, icon_url, banner_url, member_count, online_count, joined, verified }]`. `category` vide ou `home` : toutes ; autre valeur : 400. `q` (100 caractères) cherche dans le nom et la description. Les serveurs dont l’appelant est banni n’y figurent pas.
- `POST /guilds/{id}/discover-join` : rejoint un serveur public sans invitation, par le même chemin qu’une invitation (bannissement vérifié, `GUILD_CREATE`, `GUILD_MEMBER_ADD`, automatisations `member_join`) ; répond comme `POST /invites/{code}` avec `code` vide ; 403 `40068` pour un serveur non public.
- `GET /applications/{id}/discovery` et `PATCH /applications/{id}/discovery` (J42, propriétaire de l’application seulement, 404 pour tout autre compte) : `{ is_discoverable, category, tags, verified }`, désactivé par défaut (aucune ligne avant le premier enregistrement). `category` vaut `games`, `entertainment`, `moderation_tools`, `social`, `services` ou `null` ; `tags` : 3 au plus, de 2 à 24 caractères chacun, espaces regroupés, doublons sans égard à la casse retirés, caractère de contrôle refusé (400). Rendre public sans catégorie : 400 ; corps vide : 400 ; champs inconnus, `verified` compris : 422. 20 modifications par minute, seau partagé avec les serveurs.
- `GET /applications/discover?category=&q=` (J42, session requise) : 48 applications publiques au plus, celles qui ont une catégorie, dont ni le propriétaire ni le compte robot ne sont supprimés ; les vérifiées d’abord puis par nombre de serveurs, `[{ id, bot_id, name, description, category, tags, icon_url, banner_url, guild_count, command_count, verified, can_install }]`. `icon_url` et `banner_url` sont l’avatar et la bannière du compte robot (chemins locaux). `can_install` vaut vrai si l’appelant a `MANAGE_GUILD` sur au moins un serveur où le robot n’est pas encore. `category` vide ou `now` : toutes ; autre valeur : 400. `q` cherche dans le nom, la description et les tags. L’ajout lui-même passe par `POST /applications/{id}/install` (inchangé).
- `PATCH /admin/discovery/guilds/{id}` et `PATCH /admin/discovery/applications/{id}` (J42, `InstanceAdmin` : administrateur d’instance à double authentification, sans sudo) : corps `{ verified }` seul (champ inconnu : 422), pose ou retire le badge « vérifié par l’administration » ; rendent respectivement le `GuildDiscovery` ou l’`ApplicationDiscovery` à jour ; 404 pour un identifiant inconnu, 403 pour un compte qui n’est pas administrateur. La vérification survit aux modifications du propriétaire.

### Noms réservés

- Le pliage des noms réservés (400 `40056`) couvre en plus les lettres mathématiques, cerclées, entre parenthèses, encadrées, les indicateurs régionaux, les petites capitales, les exposants et indices, les lettres de type « letterlike », les chiffres romains, les majuscules grecques et cyrilliques qui ressemblent à H, B, M, T, K, les lettres cherokee et lisu proches, et les confusions `rn`/`m`, `vv`/`w`, `cl`/`d`, `1`/`i`/`l`.

### En-têtes

- Toutes les réponses portent en plus `Permissions-Policy` et `Cross-Origin-Opener-Policy: same-origin` ; derrière HTTPS, chaque `Set-Cookie` reçoit `Secure`.
- Les requêtes mutantes avec un en-tête `Origin` étranger sont refusées en 403 `40066` (même règle que l’ouverture d’un WebSocket).

## Boîte de réception unifiée, sourdines temporaires et conversations fermées (J40)

### Sourdines temporaires

- Les réglages de notification (`PATCH /users/@me/settings`) acceptent la portée `dm` en plus de `global`, `guild` et `channel` : `{ "scope": "dm", "scope_id": "<conversation>", "level": …, "muted_until": …, "suppress_everyone": … }`. L’appelant doit être destinataire de la conversation (404 sinon, comme pour `GET /dms/{id}`). Seul `muted_until` compte pour une conversation : son `level` ne décide de rien, le réglage global garde le dernier mot. `GET /users/@me/settings` ne rend que les réglages `dm` des conversations dont l’utilisateur est encore destinataire ; ils sont triés après les salons.
- `muted_until` (secondes Unix, `null` : pas de sourdine ; 32 503 680 000 : « jusqu’à réactivation ») vaut pour un serveur, un salon ou une conversation. L’interface propose 15 minutes, 1 heure, 8 heures, 24 heures et « Jusqu’à réactivation ».
- Expiration côté serveur : toutes les 5 s, le serveur remet à `null` chaque `muted_until` échu (la ligne et son niveau restent) et envoie `USER_SETTINGS_UPDATE` à chaque utilisateur concerné. Une sourdine échue ne coupe déjà plus rien entre deux balayages (`muted_until` passé). Les notifications push respectent la sourdine d’une conversation (`dm`), comme celles d’un serveur ou d’un salon.

### Non-lus

- `GET /users/@me/inbox/unread?guild_id=` (30 lectures par minute, partagées avec les mentions) : `{ entries, total }`. Chaque entrée reprend un état de lecture (`channel_id`, `guild_id`, `last_read_message_id`, `last_message_id`, `mention_count`, `unread_count`) avec `kind` (`channel` ou `dm`) et `muted: true` quand le salon, son serveur, la conversation ou le réglage global est en sourdine à cet instant (absent sinon). Ne figurent que les salons à discussion (texte et vocal) que l’appelant voit (`VIEW_CHANNEL`) et les conversations dont il est destinataire, qui ont quelque chose à lire (dernier message après le dernier lu, mention ou compteur non nul) ; du plus récent au plus ancien, 100 au plus, `total` comptant tout. `guild_id` limite la liste à un serveur, sans les conversations privées (404 pour un serveur dont l’appelant n’est pas membre).

### Mentions

- `GET /users/@me/mentions` accepte `guild_id` : seules les mentions des salons de ce serveur, sans messages privés, filtrées dans la requête SQL (la pagination par `next_before` reste exacte) ; 404 pour un serveur dont l’appelant n’est pas membre. La visibilité des salons est revérifiée à chaque lecture : une mention dans un salon devenu invisible disparaît.

### Marquer comme lu

- `POST /users/@me/inbox/ack` (20 par minute) avec `{ "channel_ids"?: [...], "dm_ids"?: [...] }` ou `{ "all": true }` : marque lus jusqu’au dernier message les salons et conversations nommés, ou tout ce qui a quelque chose à lire. 100 identifiants au plus ; doublons ignorés. Réponse `{ read_states }` (états après coup) ; `MESSAGE_ACK` part pour chaque état qui a changé. Erreurs : 400 pour une requête vide, `all` mêlé à des identifiants ou plus de 100 identifiants ; 404, sans rien écrire, dès qu’un identifiant désigne un salon invisible ou d’un autre serveur, une conversation dont l’appelant n’est pas destinataire, ou une conversation passée dans `channel_ids` (et inversement).

### Conversations fermées

- `POST /dms/{dm_id}/close` (30 par 10 minutes, avec l’ouverture) : retire une conversation à deux de la liste de l’appelant (`GET /dms`) sans toucher à l’autre destinataire, à l’historique ni aux droits ; `DM_DELETE` part vers toutes ses connexions. 400 pour un groupe (le quitter) ou le bloc-notes, 404 pour une conversation dont l’appelant n’est pas destinataire. La conversation revient d’elle-même au message suivant (de l’un ou l’autre) et quand l’appelant la rouvre par `POST /dms`.

## Popover Connexion, menu vocal complet, sons et overlay (J43)

### Demande de stream

- `POST /voice/stream-request` `{ user_id }` : invite doucement un participant du même salon vocal (ou du même appel privé) à partager son écran. 400 si l’appelant n’est pas assis dans un salon vocal, si la cible n’est pas assise dans le même, si elle est l’appelant lui-même ou si elle diffuse déjà (`this member is already streaming`). 403 `40086` (une seule réponse pour ne rien révéler) si la cible est un robot ou le compte système, si un blocage existe dans un sens ou dans l’autre, si elle n’a pas `VIEW_CHANNEL`, `CONNECT` et `STREAM` sur le salon (`voice_state::may_stream`) ou si elle écoute une conférence. Dans un serveur, l’appelant ne doit être ni exclu temporairement ni en attente du règlement. Limites, comptées après la validation : 6 demandes par minute et par expéditeur, une seule par minute et par destinataire (429).
- Réponse : la charge envoyée, `{ id, from, guild_id, channel_id, created_at }` (`guild_id` vaut `null` pour un appel privé), et l’événement `VOICE_STREAM_REQUEST` part vers toutes les connexions de la cible. Rien n’est stocké. L’interface affiche une notification avec « Partager l’écran » ; elle l’ignore si la cible a quitté le salon, partage déjà son écran ou ignore l’expéditeur.

### Pseudo d’un autre membre

- Nouvelle permission `MANAGE_NICKNAMES` (`1 << 21`, propre au serveur, absente des permissions de départ ; `ADMINISTRATOR` et le propriétaire l’ont). `ALL` vaut désormais `(1 << 22) - 1`.
- `PATCH /guilds/{id}/members/{user_id}/nick` `{ nick, reason? }` : `nick` obligatoire (400 s’il manque), chaîne de 32 caractères imprimables au plus ou `null` (une chaîne vide vaut `null`), noms réservés refusés comme pour `@me`. `MANAGE_NICKNAMES` (403), pas soi-même (400 : son propre pseudo passe par `PATCH /guilds/{id}/members/@me`), membre existant (404), hiérarchie des rôles (`require_outranking`, 403 ; le propriétaire n’est jamais renommé). Compte dans les 30 actions de modération par minute. Réponse : le profil de membre ; diffusion `GUILD_MEMBER_PROFILE_UPDATE` à la guilde et entrée d’audit `member_nick_update` (cible : le membre ; `changes` : `{ nick: { old, new } }` ; `reason`) seulement si le pseudo change.

### Journal d’audit

- `GET /guilds/{id}/audit-logs` accepte `target_id` : seules les entrées qui visent cet identifiant (membre, salon, rôle…), combinable avec `action_type`, `actor_id`, `before` et `limit`. C’est ce que lit la « vue du modérateur » du menu vocal.
- Nouveau type : `member_nick_update` (45 types).

### Appareils

- `GET /auth/sessions` (et `sessions` de l’export) ajoute `device` quand le serveur reconnaît l’agent : `rcord Desktop · Windows` pour un agent qui contient `rcord-desktop` (l’application de bureau ajoute `rcord-desktop/<version>` à l’agent de son moteur WebView2, avant le jeton `Edg/`), `rcord CLI`, sinon le navigateur et le système (`Edge · Windows`, `Firefox · Linux`…). Champ absent si rien n’est reconnu ; l’interface retombe alors sur sa propre lecture de `user_agent`. Rien n’en dépend côté droits : c’est un libellé.

Nouveau code : 40086 participant qu’on ne peut pas inviter à streamer (403). Aucune migration.

## API des robots v2 : modales, réponses différées, suivis, menus d’entités et voix (J45)

### Routes ouvertes aux robots

- En plus des routes de J31, un robot (`Authorization: Bot <jeton>`, plafond de 20 requêtes par 10 secondes) appelle désormais, avec exactement les contrôles d’une personne (membre, permissions de guilde et de salon, héritage de catégorie, hiérarchie `Standing::outranks`, exclusion temporaire, AutoMod, mode lent) :
  - modération : `DELETE /guilds/{id}/members/{user_id}` (expulsion), `PATCH /guilds/{id}/members/{user_id}` et `…/nick`, `PATCH …/timeout`, `GET /guilds/{id}/timeouts`, `GET /guilds/{id}/bans`, `PUT`/`DELETE /guilds/{id}/bans/{user_id}`, `POST /channels/{id}/messages/bulk-delete`, `PATCH /guilds/{id}/voice-states/{user_id}` et `…/members/{user_id}/voice`, `GET /guilds/{id}/audit-logs` ;
  - rôles : `POST`, `PATCH`, `DELETE /guilds/{id}/roles[/{role_id}]`, `GET /guilds/{id}/member-roles`, `PUT`/`DELETE /guilds/{id}/members/{user_id}/roles/{role_id}` ;
  - salons : `POST /guilds/{id}/channels`, `GET`, `PATCH`, `DELETE /channels/{id}`, `GET /channels/{id}/permissions`, `GET /channels/{id}/overwrites`, `PUT`/`DELETE /channels/{id}/overwrites/{target_id}`, `POST /channels/{id}/sync-permissions`, `GET /guilds/{id}/overwrites` ;
  - fils : `POST /channels/{id}/messages/{message_id}/threads`, `GET /channels/{id}/threads`, `GET`/`PATCH /threads/{id}`, `GET`/`POST /threads/{id}/messages` ;
  - réactions et épingles : `PUT`/`DELETE`/`GET /channels/{id}/messages/{message_id}/reactions/{emoji}`, `GET`/`DELETE …/reactions`, `GET /channels/{id}/pins`, `PUT`/`DELETE /channels/{id}/pins/{message_id}` ;
  - webhooks et invitations : `GET`/`POST /guilds/{id}/webhooks`, `DELETE /webhooks/{id}`, `GET`/`POST /guilds/{id}/invites`, `DELETE /guilds/{id}/invites/{code}`.
- Nouvelles routes de lecture (personne ou robot) : `GET /channels/{id}` (le salon, 403 sans `VIEW_CHANNEL` ; un robot reçoit aussi `adult_until`, l’identifiant du dernier message écrit quand le salon était encore 18+, absent si le salon ne l’a jamais été), `GET /channels/{id}/messages/{message_id}` (un message hydraté), `GET /guilds/{id}/members/{user_id}` → `GuildMemberDetail` `{ user, role_ids, nick?, timed_out_until? }` (membre de la guilde, 404 sinon).
- Gardes propres aux robots : un rôle ne s’attribue ou ne se retire que s’il est sous le rôle le plus haut du robot **et** que le robot détient toutes ses permissions (`ADMINISTRATOR` sauf pour un robot administrateur), sinon 403 ; un salon ne se modifie, ne se supprime et ne voit ses réglages changés (`overwrites`, `sync-permissions`) que si le robot le voit (404 sinon) ; un réglage de salon n’accorde que des permissions que le robot détient (règle commune).
- Sans l’intent `MESSAGE_CONTENT`, `GET /channels/{id}/messages`, `GET /channels/{id}/messages/{message_id}`, `GET /channels/{id}/pins`, `GET /threads/{id}/messages` et la réponse de `PATCH /channels/{id}/messages/{message_id}` vident pour un robot `content`, `attachments`, `embeds` et `app.embeds` des messages qu’il n’a ni écrits ni où il n’est mentionné, comme le gateway.
- `PATCH /channels/{id}/messages/{message_id}` accepte aussi `embeds` et `components` (mêmes bornes qu’à l’envoi) pour le seul robot auteur du message : un champ absent garde sa valeur, `[]` l’efface, le texte reste celui du message s’il n’est pas fourni (panneau rafraîchi, boutons désactivés hors interaction) ; une personne reçoit 400 `40044`, un robot sur le message d’un autre 403.
- Un robot ne peut pas se viser lui-même par `PATCH /guilds/{id}/voice-states/{user_id}` ni `…/members/{user_id}/voice` (403) : il ne lève pas un mute posé par un modérateur et ne se déplace que par l’opcode 4.
- Restent fermées aux robots (401) : création et suppression de guilde, transfert de propriété, réordonnancement des salons (`PATCH /guilds/{id}/channels`), compte, réglages, amis, messages privés, administration, partage d’écran et caméra.

### Commandes slash v2

- `CommandOption.type` admet aussi `role`, `number`, `mentionable`, `subcommand` et `subcommand_group`. Champs facultatifs : `choices` (25 au plus, `{ name (1 à 100), value }`, valeur du type de l’option : texte de 1 à 100 caractères, entier ou nombre), `min_value`/`max_value` (entier ou nombre), `min_length`/`max_length` (texte, 0 à 1 000), `autocomplete` (texte, entier ou nombre ; exclusif de `choices`), `options` (sous-commandes).
- Un niveau porte soit des options ordinaires, soit des sous-commandes et groupes (25 au plus) ; un groupe ne contient que des sous-commandes, sans groupe imbriqué ; une sous-commande ne prend ni `required`, ni choix, ni bornes. Options sérialisées de 16 384 octets au plus par commande (400 sinon).
- `POST /interactions` `{ type: "command", … }` : pour une commande à sous-commandes, `options` vaut `[{ name: "<sous-commande>", options: [...] }]` (ou deux niveaux pour un groupe) ; le serveur exige exactement une branche, refuse une valeur sur une sous-commande, une valeur hors des `choices`, hors des bornes ou de la longueur, un rôle hors du serveur et une mention qui n’est ni membre ni rôle. `INTERACTION_CREATE` porte l’arbre résolu (`options[0].type: "subcommand"`, `options[0].options`).
- `POST /interactions` `{ type: "autocomplete", channel_id, command_id, options, focused }` (30 par 10 secondes et par personne) : mêmes contrôles d’accès qu’une commande, l’option `focused` doit porter `autocomplete`. Le robot reçoit `INTERACTION_CREATE` `data: { type: "autocomplete", command_id, name, options }` (valeurs partielles bornées à 100 caractères, l’option saisie marquée `focused: true`) et répond `{ type: "autocomplete_result", data: { choices } }` (25 au plus). La requête HTTP de la personne attend 3 secondes au plus et rend `{ choices }` (vide si le robot ne répond pas).

### Composants et embeds v2

- Menus d’entités : `{ type: "user_select" | "role_select" | "mentionable_select" | "channel_select", custom_id, placeholder?, min_values?, max_values? (1 à 25), disabled? }`, seuls dans leur rangée. Un clic n’est accepté que si chaque valeur est un identifiant décimal distinct d’un membre du serveur, d’un rôle du serveur ou d’un salon que la personne voit (400 sinon) ; `INTERACTION_CREATE` porte `component_type` et `values`.
- Depuis J51e, `mentionable_select` propose à la fois les membres et les rôles du serveur (comme le menu « mentionnable » de Discord) : chaque valeur doit être l’identifiant d’un membre ou d’un rôle du serveur, `channel_types` y est refusé, et dans une conversation privée seules les personnes de la conversation sont admises. Le robot distingue un rôle d’un membre en comparant la valeur aux rôles du serveur.
- `GET /guilds/{id}/counts` (J51e) renvoie `{ member_count, online_count }` à tout membre du serveur, robot compris (404 sinon). `online_count` compte les membres connectés dont le statut n’est pas « hors ligne » : une personne invisible n’y figure pas, et aucune identité n’est donnée. C’est le seul accès d’un robot aux présences, qui ne reçoit jamais `PRESENCE_UPDATE`.
- `GET /guilds/{id}/members/{user_id}/activities` (J51e) renvoie `{ activities }` : les activités du membre telles que les voit un autre membre du serveur, donc seulement s’il partage son activité dans les serveurs, et jamais s’il est invisible ou hors ligne (liste vide). L’appelant et la cible doivent être membres du serveur (404 sinon). Un robot tiers reçoit 403 : seul le bot officiel lit cette route, qui sert au modèle `{game}` des salons vocaux temporaires de Nex ; `PRESENCE_UPDATE` reste refusé à tous les robots, et `GET /users/{id}` leur reste fermé (401). Le SDK Python l’expose par `member_activities` ; le SDK TypeScript ne l’expose pas, comme `official_ai`.
- Depuis J51a-ui, un menu d’entités admet `default_values` (identifiants décimaux distincts, `max_values` au plus) : l’interface les présélectionne, le robot y met la valeur en vigueur. `channel_select` admet `channel_types` (`text`, `voice`, `category`, `forum`, `stage`, chacun une fois ; vide = tous) : l’interface ne propose que ces types et le serveur refuse un salon d’un autre type au clic (400). `channel_types` sur un menu de membres ou de rôles : 400.
- `RichEmbed` admet `author` `{ name (256, une ligne), url? (https://), icon_url? }`, `image.url`, `footer.icon_url` et `timestamp` (millisecondes Unix, 0 à 253 402 300 799 999). Toutes les images (`thumbnail`, `image`, `author.icon_url`, `footer.icon_url`) passent par `app_media::resolve` : chemin d’un média de ce serveur ou `https://` public téléchargé, ré-encodé et servi sous `/api/v1/app-media/` (400 `40046` sinon), jamais une adresse tierce servie telle quelle (CSP `img-src 'self' data: blob:`). Le nom de l’auteur compte dans les 6 000 caractères et passe par AutoMod.
- `INTERACTION_CREATE` porte `app_permissions` : les permissions du robot dans le salon de l’interaction.

### Réponses différées, suivis et édition de la réponse

- `POST /interactions/{id}/{token}/callback` admet en plus :
  - `{ type: "deferred_channel_message", data?: { ephemeral? } }` : publie (ou montre au seul déclencheur) un message vide dont `app.interaction.deferred` vaut `true` ; l’interface affiche « <robot> réfléchit… » puis « n’a pas répondu » au-delà de 15 minutes ;
  - `{ type: "deferred_update_message" }` (composant, ou modale ouverte depuis un message) : accusé sans changement ; le déclencheur reçoit `INTERACTION_DEFERRED` `{ interaction_id, message_id }` ;
  - `{ type: "modal", data: ModalSpec }` (commande ou composant ; 400 pour une soumission de modale) ;
  - `{ type: "autocomplete_result", data: { choices } }` (autocomplétion seulement ; toute autre réponse y est refusée).
- Une interaction répondue reste valable 15 minutes (`INTERACTION_TOKEN_TTL_SECS`) pour :
  - `PATCH /interactions/{id}/{token}/messages/@original` `InteractionMessage` : remplace le texte, les embeds et les composants de la réponse (ou du message cliqué pour `update_message`/`deferred_update_message`) ; une réponse différée complétée perd `deferred` sans être marquée modifiée ;
  - `DELETE /interactions/{id}/{token}/messages/@original` ;
  - `POST /interactions/{id}/{token}/followups` `InteractionMessage` (avec `ephemeral?`) : nouveau message public ou éphémère portant `app.interaction`, 10 au plus par interaction (400 `40089`) ;
  - `PATCH`/`DELETE /interactions/{id}/{token}/messages/{message_id}` : l’original ou un suivi de cette interaction seulement (404 sinon).
- Ces routes sont sans authentification (jeton en temps constant), comptées dans le plafond du robot, et revérifient à chaque appel que le robot est encore membre du serveur (404 sinon) ; avant la première réponse elles répondent 400. Une interaction close par une modale n’accepte plus de suivi. Le jeton (troisième segment après `/interactions/` et `/webhooks/`) est masqué dans les journaux.
- Registre en mémoire borné : 4 096 interactions (expiration par entrée : 5 secondes sans réponse, 15 minutes après), 32 vivantes par personne (429) et 1 024 par application (503) ; il est purgé à la suppression d’une application, à la réinitialisation de son jeton, au départ du robot d’un serveur et à la suppression d’un compte.

### Modales

- `ModalSpec` : `custom_id` (1 à 100), `title` (1 à 45, une ligne), `components` : 1 à 5 `TextInput` `{ custom_id (distincts), label (1 à 45, une ligne), style: "short" | "paragraph", placeholder? (100), value? (pré-rempli, qui doit tenir dans le champ), required (vrai par défaut), min_length?, max_length? (1 à 4 000, min ≤ max) }`.
- Le serveur garde la modale 10 minutes (`MODAL_TTL_SECS`), une seule ouverte par personne (la suivante remplace la précédente), 2 048 au plus, liée au robot, au serveur, au salon, à la personne et au message cliqué éventuel ; il envoie `INTERACTION_MODAL_CREATE` aux seules connexions de la personne (`ModalCreate` : `id`, `interaction_id`, `application_id`, `application_name`, `application_icon_url`, `guild_id`, `channel_id`, `custom_id`, `title`, `components`, `expires_at_ms`). Le rappel du robot rend la même charge.
- `POST /interactions` `{ type: "modal_submit", modal_id, values: [{ custom_id, value }] }` : 404 pour une autre personne, une modale expirée ou déjà soumise ; 400 `40090` pour un champ inconnu ou répété, un champ obligatoire vide, une longueur hors bornes ou un retour à la ligne dans un champ court ; puis accès au salon, `SEND_MESSAGES`, exclusion et robot connecté sont revérifiés. Le robot reçoit `INTERACTION_CREATE` `data: { type: "modal_submit", custom_id, fields }` (tous les champs, dans l’ordre de la modale, vides compris) et répond comme à une commande (message, embed, mise à jour du message d’origine, éphémère ou différé).

### Voix des robots

- Voir `gateway.md` (opcode 4 des robots, `VOICE_SERVER_UPDATE`, `VOICE_STATE_REFUSED`) et `voice.md` (« Voix des robots »). `POST /voice/join` d’une personne n’annonce plus les robots dans `participants` en mode `p2p` (ils n’ont pas de pair-à-pair).

Nouveaux codes : 40087 jonction vocale refusée à un robot, 40088 trop de robots dans le salon ou l’instance, 40089 trop de suivis, 40090 modale invalide. Aucune migration : l’état différé vit dans `interaction_json` (`message_app_data`), dont la mise à jour réécrit désormais aussi ce champ.

## Connexions vérifiées (J46b)

Les comptes d’autres services ne se saisissent plus à la main : chaque connexion est prouvée par le service lui-même. Fournisseurs : `github` (OAuth 2.0 avec PKCE `S256`), `spotify` (OAuth 2.0 avec PKCE `S256`, sans secret client), `twitch` (OAuth 2.0 avec secret client ; sans PKCE en J46b, avec PKCE `S256` depuis J57), `steam` (OpenID 2.0) et `domain` (enregistrement DNS TXT ou fichier `.well-known`).

### Disponibilité

- `GET /connections/providers` → `[{ provider, method: "oauth2" | "openid" | "domain", available, refreshable, activity }]`, dans l’ordre `github`, `spotify`, `twitch`, `steam`, `riot` (depuis J49), `domain`.
- Un fournisseur OAuth 2.0 est disponible quand `RCORD_PUBLIC_URL`, `RCORD_OAUTH_ENC_KEY` et ses identifiants (`RCORD_OAUTH_<PROVIDER>_CLIENT_ID`, plus `_CLIENT_SECRET` sauf pour Spotify) sont posés ; Steam quand `RCORD_PUBLIC_URL` et `RCORD_OAUTH_STEAM_CLIENT_SECRET` (clé Web API Steam) le sont ; le domaine quand un résolveur DNS est connu (`RCORD_DNS_RESOLVER`, sinon le premier `nameserver` de `/etc/resolv.conf`), sans aucune clé OAuth. Un fournisseur indisponible répond 503 (`50003`) à `authorize`.

### Flux OAuth 2.0 et OpenID 2.0

1. `POST /users/@me/connections/{provider}/authorize` (404 pour `domain` ou un nom inconnu). Jusqu’en J49, la réponse portait une adresse `…/start?ticket=…` transférable ; depuis J57 (SEC-024), le corps est `{ desktop?, handle? }` et la réponse `{ url, expires_at, code_required }`, décrites dans « Connexions étendues et Bluesky (J57) ». Un nouveau flux du même fournisseur remplace celui en attente ; 5 flux en attente au plus par compte (429 au-delà) ; 10 `authorize` par 10 minutes et par compte.
2. Sur le web, la réponse de `authorize` porte elle-même `Set-Cookie: rcord_oauth_<provider>=<liaison>; Path=/api/v1/connections/; Max-Age=600; HttpOnly; SameSite=Lax` (`Secure` dès que `RCORD_PUBLIC_URL` est en https) et `Cache-Control: no-store` ; le client ouvre `url`, qui mène directement chez le fournisseur. Le `state` envoyé vaut `<nonce>.<HMAC-SHA256>` : la signature couvre le `nonce`, l’utilisateur, le fournisseur et l’échéance (10 minutes), avec une clé dérivée de `RCORD_OAUTH_ENC_KEY` par HKDF. Le vérificateur PKCE est dérivé du `nonce` côté serveur et ne quitte jamais le serveur. `redirect_uri` vaut toujours `<RCORD_PUBLIC_URL>/api/v1/connections/{provider}/callback`, jamais une valeur du client. GitHub reçoit `prompt=select_account` et `allow_signup=false`, Spotify `show_dialog=true`, Twitch `force_verify=true` ; Steam reçoit `openid.return_to` (adresse de retour portant le `state`) et `openid.realm` (`<RCORD_PUBLIC_URL>/`).
3. `GET /api/v1/connections/{provider}/callback?code=…&state=…` (OpenID : `?state=…&openid.*`) : le flux est retiré de la base au premier passage, valide ou non (usage strictement unique) ; refus si la signature ne correspond pas au flux enregistré (utilisateur, fournisseur, échéance), si l’échéance est passée, si le cookie de liaison manque ou ne correspond pas (navigateur ou compte différent), si le compte rcord n’existe plus. Ensuite : échange du code (avec `code_verifier` pour GitHub et Spotify) ou `check_authentication` auprès de Steam après contrôle de `openid.op_endpoint`, de `openid.return_to` (exactement l’adresse du flux), de `claimed_id` = `identity` = `https://steamcommunity.com/openid/id/<SteamID64>` et des champs signés ; lecture de l’identité (`GET https://api.github.com/user`, `https://api.spotify.com/v1/me`, `https://api.twitch.tv/helix/users`, `GetPlayerSummaries`) ; jetons chiffrés ; `USER_CONNECTIONS_UPDATE`.
4. La réponse est toujours une page HTML minimale en français (`Content-Security-Policy: default-src 'none'; style-src 'sha256-…'; img-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`, aucun script, `no-store`, `no-referrer`) qui efface le cookie de liaison et invite à fermer l’onglet. `main[data-outcome]` vaut `linked` (200, « Le compte GitHub « octocat » est maintenant relié au compte rcord « alice » »), `invalid` (400), `expired` (400 : expiré ou déjà utilisé), `other_browser` (403), `cancelled` (400 : refus chez le fournisseur), `provider_failed` (502), `unavailable` (503), `full` (400), `too_many_requests` (429, 30 pages puis une toutes les 5 s par adresse) ou `account_gone` (403). Aucun message du fournisseur n’est recopié.

### Vérification de domaine

- `POST /users/@me/connections/domain/challenge` `{ domain }` → `{ domain, token, record_name, record_value, well_known_url, expires_at }` : `token` (43 caractères aléatoires) est propre au compte et au domaine, réutilisé tant qu’il n’a pas expiré (7 jours) et conservé tant que le domaine est connecté ; `record_name` = `_rcord.<domaine>`, `record_value` = `rcord-verification=<token>`, `well_known_url` = `https://<domaine>/.well-known/rcord-verification.txt`. 10 jetons par compte au plus (429), 20 demandes par 10 minutes.
- `domain` : nom public en minuscules (un point final est retiré), 253 caractères au plus, libellés de 1 à 63 caractères `[a-z0-9-]` sans tiret en bordure, au moins deux libellés, dernier libellé non numérique ; refus (400 `40092`) des adresses IP, de `localhost` et des suffixes `local`, `localhost`, `internal`, `intranet`, `lan`, `home`, `corp`, `test`, `example`, `invalid`, `onion`, `arpa`, de tout schéma, port, chemin ou identifiant.
- `POST /users/@me/connections/domain/verify` `{ domain, method?: "any" | "dns" | "http" }` (`any` par défaut : DNS puis fichier) → 201 `UserConnection` ; 400 `40096` sans jeton demandé par l’appelant pour ce domaine, `40093` jeton introuvable (ou domaine injoignable), `40094` domaine refusé ; 10 vérifications par 10 minutes.
- DNS : requête TXT sur `_rcord.<domaine>` (client DNS du serveur, UDP puis TCP si la réponse est tronquée, identifiant aléatoire, question revérifiée, délai de 3 s) ; une chaîne TXT doit valoir exactement `rcord-verification=<token>`.
- Fichier : `GET https://<domaine>/.well-known/rcord-verification.txt`, une ligne doit valoir `rcord-verification=<token>`. Garde anti-SSRF : le nom est résolu par le même résolveur, toutes les adresses A et AAAA doivent être publiques (refus de la boucle locale, des plages privées, link-local dont `169.254.169.254`, CGNAT, multicast, documentation…), la connexion ne vise que ces adresses (aucune seconde résolution), port 443 seulement, `https` seulement, 3 redirections au plus et chacune repasse par les mêmes contrôles (une redirection vers `http://` est refusée), 5 s en tout, 4 Kio au plus.
- Un domaine vérifié garde son jeton : `refresh` relit l’enregistrement (400 `40093` s’il a disparu, la connexion reste).

### Connexions de l’appelant

- `GET /users/@me/connections` → `[UserConnection]` : `{ id, provider, external_id, name, profile_url, verified: true, metadata, show_on_profile, show_metadata, show_activity, refreshable, created_at, refreshed_at }`, dans l’ordre d’ajout. `metadata` : `{ member_since?, followers?, repositories?, premium?, creator?: "partner" | "affiliate", verified_at? }` (dates en secondes Unix). `profile_url` est construit par le serveur à partir d’un identifiant validé (`https://github.com/<login>`, `https://open.spotify.com/user/<id>`, `https://www.twitch.tv/<login>`, `https://steamcommunity.com/profiles/<SteamID64>`, `https://<domaine>`). Aucun jeton, chiffré ou non, n’est jamais renvoyé.
- `POST /users/@me/connections/{id}/refresh` → `UserConnection` relu chez le fournisseur (pseudo, lien, métadonnées ; jeton d’accès renouvelé par le jeton de rafraîchissement s’il expire dans moins d’une minute) ; 400 `40095` si le fournisseur refuse l’autorisation enregistrée ou rend un autre compte, 503 s’il est injoignable ou non configuré ; 6 par minute.
- `PATCH /users/@me/connections/{id}` `{ show_on_profile?, show_metadata?, show_activity? }` (champs inconnus refusés) → `UserConnection` ; `show_activity` n’est accepté que pour Spotify configuré (400 sinon, 503 si Spotify est indisponible). `DELETE /users/@me/connections/{id}` → 204 ; 404 pour la connexion d’un autre ; 30 changements par minute. Retirer un domaine efface aussi son jeton ; retirer ou désactiver Spotify efface l’activité affichée.
- Plafonds : 20 connexions par compte, dont 5 domaines (400 `40091`). Unicité `(user_id, provider, external_id)` : relier de nouveau le même compte met à jour la connexion en gardant ses interrupteurs. Deux comptes rcord peuvent relier le même compte externe.

### Jetons et activité Spotify

- `access_token` et `refresh_token` sont scellés en AES-256-GCM, clé dérivée de `RCORD_OAUTH_ENC_KEY` par HKDF-SHA256. En J46b : préfixe `enc1:`, données associées `<user_id>|<provider>|<external_id>` ; depuis J57 (SEC-055) : préfixe `enc2:` et données associées liées à la colonne (voir « Connexions étendues et Bluesky (J57) »). Sans `RCORD_OAUTH_ENC_KEY`, GitHub, Spotify et Twitch restent indisponibles. Les jetons ne sont jamais journalisés (la requête des pages de retour est masquée par `request_log`).
- « Afficher Spotify comme statut » (`show_activity`) : toutes les 30 s, pour au plus 200 comptes connectés au gateway, le serveur lit `GET https://api.spotify.com/v1/me/player/currently-playing` et publie une activité `{ kind: "listening", name: "Spotify", details: <titre>, state: <artistes>, started_at, ends_at, app_icon_hint: "spotify" }` vue par les amis et les membres des serveurs communs tant que le compte n’est pas invisible ; un même titre qui dérive de moins de 3 s n’est pas republié.
- Données personnelles : `DataExport.connections` (`[UserConnection]`, sans jeton) ; la suppression du compte efface connexions, flux et jetons de domaine.

Codes nouveaux : `40091` trop de connexions, `40092` domaine invalide, `40093` jeton de domaine introuvable, `40094` domaine non public ou redirection refusée, `40095` autorisation refusée par le fournisseur, `40096` jeton de domaine non demandé. Migration `0043_j46b_verified_connections.sql`.

### Riot Games (J49)

`riot` est un fournisseur OAuth 2.0 de plus (Riot Sign On, `method: "oauth2"`, `activity: false`), qui suit exactement le flux ci-dessus : cookie de liaison, `state` signé de 10 minutes à usage unique, `redirect_uri` tirée de `RCORD_PUBLIC_URL`, jetons scellés. En J49, la liaison au navigateur passait encore par un ticket transférable et une page de départ (SEC-024) ; J57 les a supprimés.

- Disponible quand `RCORD_PUBLIC_URL`, `RCORD_OAUTH_ENC_KEY`, `RCORD_OAUTH_RIOT_CLIENT_ID` et `RCORD_OAUTH_RIOT_CLIENT_SECRET` sont posés ; sinon `available: false` et 503 à `authorize`. RSO n’est ouvert qu’aux applications approuvées par Riot (une clé de développement ne suffit pas).
- Départ : `GET https://auth.riotgames.com/authorize?response_type=code&client_id=…&redirect_uri=<RCORD_PUBLIC_URL>/api/v1/connections/riot/callback&scope=openid offline_access&state=…&code_challenge=…&code_challenge_method=S256` (PKCE `S256`, annoncé par la découverte OpenID de Riot).
- Échange : `POST https://auth.riotgames.com/token` avec `Authorization: Basic base64(<client_id>:<client_secret>)` et le corps `grant_type=authorization_code&code=…&redirect_uri=…&code_verifier=…` ; renouvellement par `grant_type=refresh_token&refresh_token=…` avec le même en-tête. Le secret n’est jamais placé dans l’adresse ni dans le corps. Un jeton de rafraîchissement renvoyé remplace l’ancien (rotation), sinon l’ancien est gardé.
- Identité : `GET https://<région>.api.riotgames.com/riot/account/v1/accounts/me` avec `Authorization: Bearer <jeton>`, où `<région>` vaut `RCORD_OAUTH_RIOT_REGION` (`europe` par défaut, `americas` ou `asia` ; une autre valeur arrête le démarrage). `puuid` (1 à 128 caractères `[A-Za-z0-9_-]`) devient `external_id` ; `name` vaut exactement `<gameName>#<tagLine>` (parties nettoyées des espaces de bord, refusées si vides, si elles contiennent `#` ou un caractère de contrôle, plus de 32 caractères pour `gameName`, plus de 10 ou une espace pour `tagLine`) ; un compte sans Riot ID est refusé (`provider_failed`). `profile_url` vaut toujours `null` (Riot n’a pas de page de profil publique) ; `metadata` est vide.
- `POST /users/@me/connections/{id}/refresh` relit le compte : un Riot ID changé chez Riot remplace `name` (jeton d’accès renouvelé d’abord s’il expire dans moins d’une minute) ; un `puuid` différent ou un jeton refusé donne 400 `40095`. `show_activity` reste refusé (400).
- Migration `0047_j49_riot_connections.sql` : `riot` admis dans les contraintes `CHECK` de `user_connections.provider` et `connection_flows.provider` (table des connexions reconstruite à l’identique, lignes gardées ; flux en attente effacés).

L’écran de connexion et d’inscription refait en J49 n’ajoute aucune route : il appelle toujours `POST /auth/login`, `POST /auth/register` et `GET /instance` ; un échec réseau de `GET /instance` est affiché « Injoignable » avec un bouton Réessayer, sans sondage périodique.

## Connexions étendues et Bluesky (J57)

Neuf fournisseurs de plus, déclarés dans un registre unique (`crates/rcord-server/src/connections/registry.rs`) : `youtube`, `bluesky`, `reddit`, `epic`, `battlenet`, `roblox`, `x`, `tiktok`, `anilist`. Instagram (API Basic Display fermée par Meta le 4 décembre 2024) et Crunchyroll (aucune API OAuth ouverte) ne sont pas proposés.

### Disponibilité

- `GET /connections/providers` → `[{ provider, method: "oauth2" | "openid" | "atproto" | "domain", category: "gaming" | "social" | "open", available, refreshable, activity }]`, dans l’ordre `github`, `spotify`, `twitch`, `steam`, `riot`, `youtube`, `bluesky`, `reddit`, `epic`, `battlenet`, `roblox`, `x`, `tiktok`, `anilist`, `domain`. Catégories : `gaming` (Steam, Riot, Epic, Battle.net, Roblox), `social` (Spotify, Twitch, YouTube, Reddit, X, TikTok), `open` (GitHub, Bluesky, AniList, domaine). L’interface n’affiche que les fournisseurs `available`.
- Un fournisseur OAuth 2.0 est disponible avec `RCORD_PUBLIC_URL`, `RCORD_OAUTH_ENC_KEY` et ses deux identifiants (`RCORD_OAUTH_<PROVIDER>_CLIENT_ID` et `_CLIENT_SECRET`, `RCORD_OAUTH_TIKTOK_CLIENT_KEY` pour TikTok). Bluesky l’est avec `RCORD_OAUTH_BLUESKY_ENABLED=true`, `RCORD_OAUTH_ENC_KEY` et un `RCORD_PUBLIC_URL` en `https://`. Sinon : `available: false`, 503 à `authorize`, le démarrage n’est jamais bloqué.

### Lancement et liaison au navigateur (SEC-024)

- `POST /users/@me/connections/{provider}/authorize` `{ desktop?: bool, handle?: string }` (champs inconnus refusés) → `{ url, expires_at, code_required }`, `Cache-Control: no-store`. `url` mène directement chez le fournisseur ; aucun ticket ni secret transférable n’y figure.
- Web (`desktop` absent ou faux) : la réponse pose `Set-Cookie: rcord_oauth_<provider>=<liaison>; Path=/api/v1/connections/; Max-Age=600; HttpOnly; SameSite=Lax` (`Secure` en https) ; `code_required: false`. Le client doit appeler `authorize` depuis l’origine de l’instance (contrôle d’origine habituel : 403 pour une origine étrangère). La page de retour ouverte sans ce cookie répond `other_browser` (403).
- Bureau (`desktop: true`) : aucun cookie ; `code_required: true`. La page de retour, après vérification complète du compte externe, affiche un code de 24 caractères (alphabet `ABCDEFGHJKLMNPQRSTUVWXYZ23456789`, groupes de 4 séparés par des tirets, `data-outcome="claim"`, `<code data-claim-code>`), valable 10 minutes et à usage unique. Le résultat attend scellé en base.
- `POST /users/@me/connections/complete` `{ code }` (tirets, espaces et minuscules tolérés) → 201 `UserConnection` et `USER_CONNECTIONS_UPDATE`. 400 `40133` pour un code inconnu, expiré, déjà utilisé, ou présenté par un autre compte que celui qui a lancé le flux (le code est alors brûlé et l’événement journalisé) ; 400 `40091` si le plafond de connexions est atteint ; 10 essais par 10 minutes et par compte.
- `state` : `<nonce>.<HMAC-SHA256>`, 10 minutes, retiré de la base au premier passage (`DELETE … RETURNING`), valide ou non. PKCE `S256` pour tous les fournisseurs OAuth 2.0 (Twitch compris) ; TikTok reçoit le défi en hexadécimal (SHA-256 du vérificateur), comme il l’exige. `redirect_uri` vaut toujours `<RCORD_PUBLIC_URL>/api/v1/connections/{provider}/callback`.
- Nouvelle issue de la page de retour : `no_account` (400), quand le compte Google n’a pas de chaîne YouTube (« Aucun profil YouTube à relier »).

### Fournisseurs OAuth 2.0

| `provider` | Portées | Authentification du client | Identité lue | `external_id` | `name` | `profile_url` |
| --- | --- | --- | --- | --- | --- | --- |
| `youtube` | `https://www.googleapis.com/auth/youtube.readonly` | corps | `GET https://youtube.googleapis.com/youtube/v3/channels?part=snippet,statistics&mine=true` | identifiant de chaîne `UC…` | titre de la chaîne | `https://www.youtube.com/channel/<id>` |
| `reddit` | `identity` | HTTP Basic, User-Agent `web:rcord:<version> (by /u/<RCORD_OAUTH_REDDIT_USERNAME>)` | `GET https://oauth.reddit.com/api/v1/me` | `id` | `u/<name>` | `https://www.reddit.com/user/<name>` |
| `epic` | `basic_profile` | HTTP Basic | `account_id` de la réponse du jeton, puis `GET https://api.epicgames.dev/epic/id/v2/accounts?accountId=…` | `account_id` | `displayName` | aucun |
| `battlenet` | `openid` | HTTP Basic | `GET https://oauth.battle.net/userinfo` | `sub` | BattleTag exact `Nom#1234` | aucun |
| `roblox` | `openid profile` | HTTP Basic | `GET https://apis.roblox.com/oauth/v1/userinfo` | `sub` | `preferred_username`, sinon `nickname` | `https://www.roblox.com/users/<sub>/profile` |
| `x` | `users.read tweet.read offline.access` | HTTP Basic | `GET https://api.x.com/2/users/me?user.fields=created_at,public_metrics` | `data.id` | `@<username>` | `https://x.com/<username>` |
| `tiktok` | `user.info.basic` | `client_key` et `client_secret` dans le corps | `GET https://open.tiktokapis.com/v2/user/info/?fields=open_id,display_name` | `open_id` | `display_name` | aucun |
| `anilist` | aucune | corps | `POST https://graphql.anilist.co` `{ Viewer { id name createdAt } }` | `id` | nom | `https://anilist.co/user/<name>` |

- `metadata` : `member_since` (YouTube, Reddit, Roblox, X, AniList), `followers` (abonnés YouTube quand la chaîne les montre, abonnés X). Aucun nouveau champ.
- Tout identifiant et tout nom sont validés avant d’être gardés ; un lien n’est construit par le serveur que depuis une valeur validée.

### Bluesky (OAuth d’ATProto)

- `authorize` exige `handle` : pseudo (`alice.bsky.social`, `@` initial, point final et majuscules tolérés, 253 caractères au plus) ou DID (`did:plc:` suivi de 24 caractères `[a-z2-7]`, ou `did:web:<domaine>`). 400 `40131` pour une valeur invalide, 400 `40132` (message unique) pour un compte introuvable, un serveur non public ou une identité incohérente.
- Résolution : pseudo → DID par l’enregistrement DNS TXT `_atproto.<pseudo>` (`did=…`, un seul), sinon `https://<pseudo>/.well-known/atproto-did` ; document du DID chez `https://plc.directory/<did>` ou `https://<domaine>/.well-known/did.json` (`id` identique, service `#atproto_pds` de type `AtprotoPersonalDataServer`) ; vérification dans les deux sens (le premier `alsoKnownAs` `at://<pseudo>` doit redonner le même DID) ; `<PDS>/.well-known/oauth-protected-resource` (un seul serveur d’autorisation) ; `<AS>/.well-known/oauth-authorization-server` (`issuer` identique à l’adresse lue, `ES256`, `S256`, portée `atproto`, `pushed_authorization_request_endpoint` et `client_id_metadata_document_supported` exigés).
- PAR : `POST` du point `pushed_authorization_request_endpoint` avec `client_id`, `response_type=code`, `code_challenge` (`S256`), `state`, `redirect_uri`, `scope=atproto`, `login_hint` et une preuve DPoP ES256 (`typ: dpop+jwt`, `jwk` public, `jti`, `htm`, `htu` sans requête, `iat`, `nonce`). Une réponse 400 `use_dpop_nonce` avec `DPoP-Nonce` est rejouée une fois avec le nonce reçu ; le dernier nonce est gardé pour l’échange suivant. `url` vaut `<authorization_endpoint>?client_id=…&request_uri=…`.
- Retour : `iss` doit égaler l’émetteur enregistré ; échange du code avec `code_verifier` et preuve DPoP ; `token_type: DPoP`, portée contenant `atproto` et `sub` égal au DID résolu exigés. `external_id` = DID ; `name` = `@<pseudo>` ; `profile_url` = `https://bsky.app/profile/<pseudo>` ; `metadata` lus sans jeton par `https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile` (date d’inscription, abonnés).
- `refresh` relit le document du DID et revérifie le pseudo dans les deux sens ; un pseudo changé chez Bluesky remplace `name`.
- `GET /api/connections/bluesky/client-metadata.json` (hors `/api/v1`, sans session) → `{ client_id, client_name: "rcord", client_uri, application_type: "web", grant_types: ["authorization_code", "refresh_token"], response_types: ["code"], redirect_uris: ["<RCORD_PUBLIC_URL>/api/v1/connections/bluesky/callback"], scope: "atproto", token_endpoint_auth_method: "none", dpop_bound_access_tokens: true }` ; `client_id` est exactement l’adresse de ce document. 404 quand Bluesky est indisponible.

### Sécurité commune

- Sortie réseau (fournisseurs, DID, PDS, serveurs d’autorisation) : `https` sur le port 443 seulement, toutes les adresses résolues publiques (refus de la boucle locale, RFC 1918, link-local, CGNAT, multicast, adresses IPv6 privées et link-local, IPv4 transposées), connexion épinglée sur ces adresses, aucune redirection suivie, délais courts, réponses bornées.
- Scellement (SEC-055) : `enc2:` AES-256-GCM, données associées `<user_id>|<provider>|<colonne>|<external_id>` avec `colonne` = `access`, `refresh` ou `dpop` (clé privée DPoP de Bluesky). La colonne `session` ne garde que des adresses publiques (PDS, émetteur, points du jeton et de révocation) et le dernier nonce DPoP, jamais un secret. Un chiffré recopié dans une autre colonne ou une autre ligne ne s’ouvre pas. Les valeurs `enc1:` de J46b sont lues puis rescellées en `enc2:` au démarrage. Aucun jeton ni clé n’est renvoyé, journalisé ou exporté.
- `DELETE /users/@me/connections/{id}` révoque d’abord le jeton chez le fournisseur quand un point de révocation existe (GitHub, Twitch, YouTube, Reddit, Epic, Roblox, X, TikTok, Bluesky avec preuve DPoP), sans attendre ni échouer si le fournisseur ne répond pas, puis efface la ligne (204).
- `POST /users/@me/connections/{id}/refresh` : 6 par minute et par compte ; relit nom, pseudo, BattleTag et métadonnées publiques.
- Vue publique (`details.connections` de `GET /users/{id}`) inchangée : ni `external_id`, ni interrupteurs, ni jeton ; `metadata` seulement si `show_metadata`.
- Export des données personnelles : `DataExport.connections` couvre les nouveaux fournisseurs, sans jeton ni clé DPoP.

Codes nouveaux : `40131` pseudo Bluesky invalide, `40132` compte Bluesky introuvable, `40133` code de connexion invalide. Migration `0058_j57_extended_connections.sql` : tables `user_connections` et `connection_flows` reconstruites sans `CHECK` restrictif sur le fournisseur (lignes gardées, flux en attente effacés), colonnes de la clé DPoP et de la session du flux, résultats en attente des flux de bureau.

## Durcissement J47d (remédiation de l’audit J47a)

- Codes nouveaux : `40097` rôle géré par une application installée (jamais attribué ni retiré à la main), `40098` animation trop lourde (trop d’images ou de pixels, refusée à la lecture des en-têtes), `40099` image trop grande (16 384 px de côté, 40 Mpx), `40100` image illisible. Les trois derniers valent pour avatars, bannières, icônes, emojis, stickers, avatars d’application et pièces jointes.
- Bannières animées : une animation dont la sortie dépasserait 60 Mpx est sous-échantillonnée (une image sur deux, trois ou quatre, délais cumulés) au lieu d’être refusée : un GIF 1280×720 de 135 images devient 68 images 960×540 de même durée. Au-delà d’un pas de 4 : `40098`.
- Permissions de salon : `PUT`, `DELETE` et la synchronisation des écrasements répondent 404 pour un salon invisible ; seuls les bits modifiés doivent être tenus dans le salon (403 sinon). `PATCH /channels/{id}` qui change `parent_id` et `PATCH /guilds/{id}/channels` (ordre) exigent de voir la catégorie cible et d’y gérer les salons ; un salon invisible n’est que renuméroté.
- Exclusion et règlement : pendant une exclusion (`40035`) ou tant que le règlement n’est pas accepté (`40079`), toute route d’écriture répond 403, y compris édition, réaction, épingle, fil, forum, tableau blanc et modération ; la lecture reste ouverte. Exclusion et sourdine serveur survivent à un départ et reviennent avec le membre.
- Webhooks : créer, lister, modifier ou supprimer exige `MANAGE_WEBHOOKS` et, pour le salon du webhook, `VIEW_CHANNEL` et `SEND_MESSAGES` ; `GET /guilds/{id}/webhooks` ne liste que les salons visibles.
- Envois : trois envois simultanés par compte ; les suivants attendent un créneau (120 s au plus, puis 429). La taille reçue est réservée avant la relecture des quotas : deux envois parallèles ne dépassent plus un quota (413 `40063`).
- Administration : toute route `/admin/…` autre que `GET` et `HEAD` exige une confirmation sudo fraîche (403 `40058`) ; suspendre un compte arrête aussi ses robots.
- Connexion : au-delà de 30 essais par minute sur des noms inconnus (toute l’instance), 503 `50004` sans hachage ; `POST /auth/login` et `/auth/register` partagent un seau par réseau (90 d’avance, 0,3 par seconde) ; le verrou de mot de passe est tenu par compte (`login:{id}`) et les essais parallèles sont réservés avant Argon2. `POST /auth/register` vérifie le code d’invitation avant le nom et le hachage ; deux noms égaux après NFKC et repli de casse sont le même nom.
- Appareils de confiance : `POST /users/@me/password`, l’activation et la désactivation de la 2FA renvoient `device_token` (jeton neuf de l’appareil courant) ; les autres appareils de confiance sont oubliés.
- Chiffrement de bout en bout : `GET /users/@me/e2ee-key` répond 200 `null` sans clé (404 avant J47d) ; `PUT /users/@me/e2ee-key` qui remplace une clé publiée différente exige une confirmation sudo fraîche (403 `40058`).
- Vérification de domaine : chaque redirection suivie doit viser un nom de domaine public valide ; injoignable et refusé répondent le même `40094`.
- Robots : création d’application et de webhook plafonnées dans la transaction ; réponses éphémères bornées à 4 Mio par robot et 32 Mio en tout ; les extraits d’AutoMod et des signalements ne montrent que les salons visibles du modérateur.

## Interface et sécurité côté client (J47e)

- `ui.avatar_motion` dans `GET` et `PATCH /users/@me/settings` : `"hover"` (avatars, bannières et icônes animés au survol ou à la parole) ou `"always"` ; absent tant que le compte n’a rien choisi. Un `PATCH` d’une autre valeur répond 422. Gardé dans `user_ui_preferences.avatar_motion` (migration `0045`, `CHECK` sur les deux valeurs, `NULL` par défaut), poussé par `USER_SETTINGS_UPDATE`. Au premier `READY` d’un compte sans choix, le client envoie une seule fois sa préférence locale « toujours ».
- `PUT /users/@me/keybinds` : un raccourci `global: true` exige `Ctrl`, `Alt` ou `Meta`, sauf sur `F1` à `F24` et le pavé numérique (`Numpad…`) ; sinon 400 « a global keybind needs Ctrl, Alt or Win… ». Un raccourci non global garde les règles précédentes. Le client applique la même règle à l’édition et rétrograde en raccourci de fenêtre un raccourci global reçu qui ne la respecte pas ; l’application de bureau refuse de l’enregistrer dans Windows (l’appuyer-pour-parler n’est pas concerné).
- `POST /dms/{id}/typing` vers un correspondant qui vous a bloqué (ou que vous avez bloqué) répond 200 sans émettre `TYPING_START`, au lieu de 403 : l’indication ne révèle plus le blocage et ne remplit plus la console.
- Messages d’erreur d’image : l’interface traduit `40098` (animation trop longue : 460 images en 960 × 540 pour une bannière, 2 000 images et 400 Mpx cumulés sinon), `40099`, `40100`, 413 et le 400 de format par emplacement (avatar, bannière, icône, bannière de serveur, icône de groupe).

## TURN, pièces chiffrées, WebP animés, GIF, accueil et AutoMod avancé (J48)

### TURN

- `POST /voice/join` (salon ou appel privé) ajoute `turn: { urls, username, credential, ttl_secs, expires_at }` quand `RCORD_TURN_URLS` et `RCORD_TURN_SECRET` sont posés ; le champ est absent sinon (JSON d’avant J48 inchangé). `username` vaut `<expires_at>:<user_id>`, `credential` est `base64(HMAC-SHA1(RCORD_TURN_SECRET, username))` en base64 standard avec remplissage (schéma « REST API » de coturn, `use-auth-secret`) ; chaque jonction tire un identifiant neuf, jamais un mot de passe statique. Le client l’ajoute à `iceServers` de chaque `RTCPeerConnection` (SFU et pair-à-pair) et garde le repli par le relais WebSocket.

### Pièces jointes des conversations secrètes

- `POST /uploads` accepte le champ multipart `encrypted` (`true`/`false`). Vers une conversation secrète (`dm_id` d’un MP `is_encrypted`), il est **obligatoire** (sinon 400 `40037`) ; ailleurs il est refusé (400 `40037`). Un envoi chiffré n’admet ni `duration_ms`, ni `waveform`, ni `spoiler` (400), doit compter au moins 17 octets (étiquette GCM), et suit les mêmes quotas, la même taille maximale et le même plafond d’envois en attente qu’un fichier ordinaire. Le serveur ignore le nom et le type annoncés : il garde `filename: "encrypted.bin"`, `content_type: "application/octet-stream"`, ni sondage d’en-tête, ni traitement d’image, ni miniature.
- `Attachment.encrypted: true` (absent sinon). `PATCH /uploads/{id}` (spoiler) répond 404 pour un envoi chiffré.
- `POST /dms/{id}/messages` d’une conversation secrète accepte `attachment_ids` avec `encrypted` (le contenu reste vide) ; seuls des envois chiffrés de l’auteur, en attente, s’y rattachent, et un envoi chiffré ne se rattache jamais à un message clair ni à un message de salon (400 « attachment_ids must name uploads of yours that are not attached to a message yet »). `E2EE_CIPHERTEXT_MAX_CHARS` passe à 32 768 (65 536 depuis J59b).
- Service : `GET /attachments/{id}/download?…` et `GET /attachments/{id}` d’un envoi chiffré répondent toujours `Content-Type: application/octet-stream`, `Content-Disposition: attachment; filename="encrypted.bin"`, `X-Content-Type-Options: nosniff` et la CSP `sandbox` des fichiers ; la variante `thumb=1` répond 404.
- Format côté client (jamais lu par le serveur) : un message avec fichiers est scellé avec les données associées `<dm_id>:<auteur>:<sender_key_id>:v2` et contient `{"v":2,"text":"…","files":[{"id","key","iv","name","type","size","digest"}]}` ; chaque fichier est chiffré en AES-256-GCM par une clé aléatoire avec les données associées `rcord-e2ee-file-v1:<dm_id>` ; `digest` est le SHA-256 du blob. Un message sans fichier garde le format v1 (données associées sans `:v2`). Le client ne télécharge que les pièces listées par le serveur sur le message, déchiffre en mémoire, n’affiche en ligne que PNG, JPEG, GIF, WebP, WAV, Ogg, WebM, MP4 et MP3 reconnus par leurs premiers octets, et révoque chaque URL `blob:` au démontage.
- Porte commune côté client (`lib/api.ts`) : avant toute requête qui porte un texte, un fichier ou un sondage vers une conversation privée, et avant de rejoindre son appel, son tableau blanc ou une activité, le client vérifie que la conversation est ordinaire. Il lit `GET /dms/{id}` s’il ne la connaît pas, et n’envoie rien si elle est secrète ou si la réponse manque. Un envoi chiffré annonce toujours le nom `encrypted.bin` et jamais le type du fichier, y compris par `POST /uploads/sessions` : le nom, le type et la légende voyagent dans le message scellé.

### WebP animés en pièce jointe

- Un WebP animé est relu par ses blocs RIFF avant tout décodage : `VP8X` premier, `ANIM` présent, au plus 2 000 images (`ANMF`), canevas × images ≤ 400 Mpx (`40098`), canevas ≤ 40 Mpx et 16 384 px (`40099`), chaque image dans le canevas et faite d’un seul `VP8`/`VP8L` (avec `ALPH` facultatif), sinon `40100`. Le fichier stocké est recopié bloc à bloc sans `EXIF`, `XMP` ni `ICCP` (drapeaux `VP8X` réduits à alpha et animation), puis chaque image est décodée sous les limites mémoire ; une image corrompue répond `40100`. La miniature vient de la première image.
- `Attachment.animated: true` pour un GIF de plus d’une image ou un WebP animé (absent sinon). L’interface affiche l’original animé, ou la miniature fixe avec un badge et l’animation au survol quand le mouvement est réduit.

### GIF

- `GET /gifs/library?q=&tag=` → `{ mode: "members"|"admins"|"off", can_import, results: [GifResult], tags: [{ tag, count }] }` (48 résultats, 20 tags, tri par usages puis récence ; 60 par minute).
- `POST /gifs/library` (multipart : `file`, `title` ≤ 100, `tags` séparés par virgules ou espaces, 8 au plus, lettres, chiffres, `-` et `_`, 24 caractères) → 201 `GifResult`. GIF ou WebP animé de 8 Mio au plus, relu comme une pièce jointe (`40098`–`40100`), compté dans le quota de l’auteur ; 100 GIF par compte, 10 imports par heure ; `RCORD_GIF_LIBRARY=off` ou `admins` → 403 `40104`.
- `DELETE /gifs/library/{id}` (auteur ou administrateur de l’instance, sinon 403), `POST /gifs/library/{id}/use` (compte d’usages), `GET /gifs/library/{id}/media?exp&sig` (lien signé, sans authentification, `nosniff`, CSP `sandbox`).
- `GET /gifs/recent` → `{ results }` : les 24 derniers GIF envoyés par l’appelant encore visibles.
- `GifResult` gagne `source: "library"`, `library_id`, `tags` et `removable` (absents par défaut). `GET /gifs/search` ajoute les GIF de la bibliothèque correspondants. `PUT /users/@me/gif-favorites` accepte `{ library_id }` (clé `l<id>`, `available: false` si le GIF est retiré).
- Source JSON (`RCORD_GIF_PROVIDER=json`) : `GET <RCORD_GIF_JSON_URL>?q=&limit=` doit répondre `{ "results": [{ "id", "title", "url", "preview_url", "width", "height" }] }` ; seuls les médias `https://` (sans port ni identifiants) des hôtes admis sont gardés, puis relayés par `GET /gifs/media/{jeton}` (GIF ou WebP), toujours à travers la garde anti-SSRF. `GifSearch.provider` vaut alors l’hôte de la source.

### Accueil (onboarding)

- `GET /guilds/{id}/onboarding` (membre) → `MemberOnboarding { guild_id, onboarding: { guild_id, enabled, prompts, default_channel_ids, updated_at? }, option_ids, granted_role_ids, completed_at?, pending }` : rôles inexistants et salons invisibles pour l’appelant retirés, questions vides omises. `pending` = accueil actif et aucune réponse.
- `GET /guilds/{id}/onboarding/config` (`MANAGE_GUILD`) : configuration, sans les salons que ce gestionnaire ne voit pas. `hidden_channels` (par réponse) et `hidden_default_channels` en donnent le nombre ; une réponse faite seulement de ces salons arrive sans intitulé. Renvoyer ces nombres garde ces salons ; `0` ou rien les retire.
- `PUT /guilds/{id}/onboarding` (`MANAGE_GUILD`, jamais un robot) `{ enabled, prompts: [{ id, title, single_select?, required?, options: [{ id, label, description?, role_ids, channel_ids, hidden_channels? }] }], default_channel_ids, hidden_default_channels?, updated_at? }` : 5 questions, 12 réponses, 5 rôles et 5 salons par réponse, 10 salons recommandés (salons gardés compris), identifiants `[a-z0-9_-]{1,16}` distincts, chaque réponse donne un rôle ou un salon. Chaque rôle doit exister (ni `@everyone`), ne pas être géré par une application (403 `40097`), ne donner que `VIEW_CHANNEL`, `SEND_MESSAGES`, `CONNECT`, `SPEAK`, `ATTACH_FILES`, `ADD_REACTIONS` ou `STREAM`, y compris par ses réglages de salon (403 `40103`), et être délégable par l’éditeur (sous son rôle le plus haut, permissions qu’il détient ; 403 sinon). Les salons doivent être visibles de l’éditeur. `updated_at` suit la même règle que pour le guide du serveur, et un nombre de salons gardés qui ne correspond plus donne aussi 403 `40183`. Journal `onboarding_update`, événement `GUILD_ONBOARDING_UPDATE`.
- `PUT /guilds/{id}/onboarding/answers` `{ option_ids }` (membre humain, participation exigée : `40035`, `40079`, `40102`) : réponses validées (choix unique, questions obligatoires), rôles revérifiés à chaque réponse contre l’éditeur enregistré (un rôle qu’il ne peut plus déléguer n’est pas donné). Les rôles donnés par l’accueil et décochés sont retirés ; un rôle déjà tenu autrement n’est jamais pris ni retiré. 10 par minute.

### AutoMod avancé

- `trigger_type: "spam"` : `trigger_metadata.spam_count` (2–20, 4), `spam_window_secs` (5–600, 30), `similarity` (50–100 %, 85). Un message de membre publié par `POST /channels/{id}/messages` (fils compris) est comparé aux messages récents du même auteur sur toute la guilde (texte normalisé NFKC, sans accents ni ponctuation, lettres répétées réduites, 256 caractères, ressemblance par trigrammes) ; un texte de moins de 3 lettres ou chiffres ne compte pas. Actions : `block_message`, `send_alert`, `timeout`. `matched` vaut `<n>x/<fenêtre>s`.
- `trigger_type: "raid"` : `join_threshold` (3–500, 10), `join_window_secs` (10–3 600, 60), `lockdown_secs` (60–86 400, 900). Actions : `send_alert`, `pause_invites`, `hold_newcomers` (et seulement elles ; `block_message` et `timeout` y sont refusés, comme `pause_invites` et `hold_newcomers` sur une règle de messages). Les arrivées comptées sont celles par invitation et par Découvrir, jamais les installations de robots.
- Confinement : `GET /guilds/{id}/automod/raid` (`MANAGE_GUILD`) → `{ guild_id, active, rule_id?, started_at?, until?, joins, pause_invites, hold_newcomers }` ; `DELETE /guilds/{id}/automod/raid` le lève (journal `automod_raid_lift`). Son ouverture écrit `automod_raid_lockdown` et poste une alerte `trigger_type: "raid"` (`matched: "<arrivées>/<fenêtre>s"`, auteur : l’arrivée qui a franchi le seuil).
- Pendant un confinement : `POST /invites/{code}` et `POST /guilds/{id}/discover-join` répondent 403 `40101` ; `GET /invites/{code}` porte `paused: true` ; les membres humains arrivés depuis `started_at − join_window_secs` (ni propriétaire, ni robot, ni administrateur) reçoivent 403 `40102` sur toute route d’écriture, comme une exclusion, jusqu’à `until`.
- Codes : `40101` invitations suspendues, `40102` nouvel arrivant en attente, `40103` rôle d’accueil refusé, `40104` bibliothèque GIF fermée. Types de journal : `automod_raid_lockdown`, `automod_raid_lift`, `onboarding_update`.
- Export RGPD : `onboarding_answers` et `library_gifs` (absents quand vides) ; la suppression du compte efface les réponses et les GIF importés.

## API des robots v3 : menus contextuels, fichiers, MP, permissions, exclusions, journal et voix (J50a)

### Menus contextuels d’application

- `ApplicationCommand` et `CommandSpec` gagnent `type` (entier : `1` commande slash, `2` menu `USER`, `3` menu `MESSAGE` ; `1` par défaut, toujours renvoyé) et `default_member_permissions` (bits ; absent = tout le monde, `0` = administrateurs seulement). Un menu a un nom de 1 à 32 caractères sans espace en bord (majuscules, espaces et accents admis), ni `description` ni `options` (400 sinon). Unicité par application, portée, **type** et nom : une commande slash `ping` et un menu `ping` coexistent.
- Plafonds de `PUT /applications/{id}/commands?guild_id=` : 50 commandes slash toutes portées confondues (`40047`, inchangé) ; 5 menus `USER` et 5 menus `MESSAGE` par portée (400 `40105`). Les menus ne comptent pas dans les 50.
- `GET /guilds/{id}/commands` ne liste une commande à `default_member_permissions` qu’au membre qui détient ces bits au niveau du serveur (`ADMINISTRATOR` et propriétaire : tout). `POST /interactions` la refuse en 403 à un autre membre, et refuse en 404 une commande d’un autre type que celui demandé.
- `POST /interactions` accepte `{ type: "user_command", channel_id, command_id, target_id }` (cible : membre du serveur, 404 sinon) et `{ type: "message_command", channel_id, command_id, target_id }` (message du salon, 404 sinon). Réponse 202 `{ id, application_id, deadline_ms: 3000 }` : la réponse initiale du robot est exigée en **3 secondes** (5 pour une commande slash, inchangé), puis le jeton vaut 15 minutes pour les suivis. Réponses admises : message, éphémère, différée, suivis, modale (5 champs) ; une soumission de modale ne rouvre pas de modale.
- Le message produit porte `app.interaction.context_menu: true` (l’interface affiche le nom sans `/`).
- La réponse à un composant porte `app.interaction.control` : `button`, `menu` ou `form` (soumission d’une modale). `name` reste l’identifiant technique du composant ; l’interface écrit « a utilisé un bouton » et ne le montre pas. Absent d’une commande et des messages plus anciens.

### Fichiers envoyés par les robots

- `POST /channels/{id}/messages`, `PATCH /channels/{id}/messages/{mid}`, `POST /interactions/{id}/{token}/callback` (`channel_message`, `update_message`), `POST /interactions/{id}/{token}/followups` et `PATCH /interactions/{id}/{token}/messages/{ref}` acceptent `multipart/form-data` : une partie `payload_json` (le corps JSON habituel, 256 Kio au plus) et des parties `files[n]` (`n` de 0 à 99, nom de fichier dans `Content-Disposition`). Réservé aux robots (400 pour une personne). Le corps JSON reste plafonné à 2 Mio ; une requête multipart à la taille maximale de l’instance plus 64 Kio.
- 10 fichiers au plus par message (400 `40110` dès le 11e, rien n’est gardé). `payload_json.attachments` : `[{ id, filename?, description?, spoiler? }]` ; `id` numérique = index `n` d’une partie, `id` texte = pièce existante à garder (modification seulement). `description` (texte alternatif) : 1 024 caractères imprimables au plus ; `Attachment` la renvoie.
- Mêmes contrôles qu’un envoi humain : `ATTACH_FILES`, taille maximale de l’instance par fichier, quotas personnel et global, type détecté par les octets (un HTML devient du texte servi en téléchargement), ré-encodage des images, nom assaini, URL signées. Débit propre aux robots : 60 fichiers par minute (429).
- Embeds : `image`, `thumbnail`, `author.icon_url` et `footer.icon_url` admettent `attachment://<nom>` ; le nom doit désigner une image PNG, JPEG, GIF ou WebP du même message (400 `40109` sinon, y compris sans fichier). La référence est gardée telle quelle et remplacée à chaque lecture par l’URL signée de la pièce ; l’interface ne liste pas une deuxième fois une pièce montrée dans un embed.
- Modification : les fichiers fournis s’ajoutent ; si `attachments` est présent, seules les pièces qu’il cite (par identifiant) sont gardées, les autres sont supprimées. Réponse éphémère avec fichiers : 400 `40111`.

### Messages privés ouverts par un robot

- `POST /users/@me/channels` `{ recipient_id }` (personne ou robot) : renvoie la conversation 1 à 1 existante ou la crée. Pour un robot : 5 ouvertures par minute (429), puis refus 403 distincts, dans cet ordre : `40106` aucun serveur commun, `40107` blocage (dans un sens ou l’autre), `40108` réglage « messages privés » du membre fermé (`dm_privacy: friends_only`). Une personne suit les règles de `POST /dms`.
- `POST /dms/{id}/messages` accepte un robot destinataire : texte seulement (ni sondage, ni sticker, ni transfert, 400), pas de groupe ni de conversation secrète (`40048`), 1 message par seconde et par conversation (429), règles de `POST /users/@me/channels` revérifiées à chaque envoi. Le robot reçoit les événements `DM_*` avec l’intent `DIRECT_MESSAGES`.
- Un membre ne peut toujours pas écrire à un robot (`40048`) : la conversation s’affiche avec un bandeau « Conversation ouverte par l’application » et un bouton de blocage (`PUT /friends/{id}/block`).

### Surcharges de permissions par salon

- Nouvelle permission `MANAGE_ROLES` (`1 << 22`, « Gérer les permissions »), propre aux salons. La migration `0048` la donne à tout rôle qui avait `MANAGE_CHANNELS`.
- `PUT /channels/{id}/permissions/{target_id}` `{ type: 0 rôle | 1 membre, allow, deny }` → `{ id, type, allow, deny }` ; `DELETE` sur la même route → 204. Les routes `/channels/{id}/overwrites/{target_id}` et `POST /channels/{id}/sync-permissions` suivent les mêmes règles.
- Droit requis : `MANAGE_ROLES` dans ce salon (ou propriétaire du salon temporaire). Refus 403 : `40112` bit modifié détenu ni dans ce salon, ni dans sa catégorie parente, ni au niveau du serveur (depuis J50b, union de la règle J50a et de celle de Discord : un robot qui a refusé `SEND_MESSAGES` à @everyone peut lever ce verrou, et un délégué qui ne tient un bit que par une surcharge du salon le délègue toujours), `40113` accorder ou refuser `MANAGE_ROLES` sans `ADMINISTRATOR`, `40114` rôle placé strictement au-dessus du rôle le plus haut de l’auteur (`@everyone` toujours modifiable).
- `GET /channels/{id}`, `GET /guilds/{id}/channels` et `READY` portent `permission_overwrites: [{ id, type, allow, deny }]`. Un salon invisible n’est plus listé (une catégorie l’est, sans sujet, si un de ses salons est visible) ; `CHANNEL_CREATE` et `CHANNEL_UPDATE` ne partent qu’aux membres qui voient le salon.
- Journal : `overwrite_create`, `overwrite_update`, `overwrite_delete`.

### Exclusions temporaires

- `PATCH /guilds/{id}/members/{uid}/timeout` `{ duration_secs, reason? }` : durée libre de 10 secondes à 28 jours (`2 419 200`), `0` ou `null` lève l’exclusion (400 hors bornes). `PATCH /guilds/{id}/members/{uid}` `{ communication_disabled_until }` reste admis (instant futur, 28 jours au plus). Refus 403 sur le propriétaire, un administrateur ou un membre de rang égal ou supérieur. Les exclusions en cours, stockées comme une échéance, sont inchangées. Préréglages de l’interface : 60 s, 5 min, 10 min, 1 h, 1 jour, 1 semaine, plus une durée personnalisée.

### Journal d’audit et raison des robots

- `GET /guilds/{id}/audit-logs` accepte `user_id` (alias d’`actor_id`) et `after` (entrées plus récentes, du plus ancien au plus récent) en plus de `action_type`, `target_id`, `before` et `limit` (1 à 100, 50).
- En-tête `X-Audit-Log-Reason` sur toute route : UTF-8 encodé en URL, 512 caractères au plus après décodage (400 sinon). Il devient la raison de chaque entrée écrite par la requête pour son auteur, quand le corps n’en donne pas.

### Voix des robots sur plusieurs serveurs

- Un robot tient un salon vocal par serveur. `RCORD_BOT_VOICE_MAX` (1 à 256, 16 par défaut) borne le nombre total de sièges de robots de l’instance (`VOICE_STATE_REFUSED` `40088` au-delà). Voir `voice.md`.

### Inventaire pour J51

- Faits et vérifiés : suppression groupée (2 à 100), création, modification et suppression de salons vocaux et de catégories par un robot (nom, parent, position, limite d’utilisateurs) avec `MANAGE_CHANNELS`.
- Manques listés, non faits : refus des messages de plus de 14 jours dans la suppression groupée, pagination de `GET /guilds/{id}/bans` (`limit`, `before`, `after`), `allowed_mentions` (`parse`, `users`, `roles`, `replied_user`).

## SDK 0.3 des robots (J50b)

Aucune route nouvelle. Correction d’une règle J50a : les bits d’une surcharge (`PUT` et `DELETE /channels/{id}/permissions/{target_id}`, `/overwrites/`, `POST /channels/{id}/sync-permissions`) se comparent à l’union des permissions de l’auteur dans le salon (règle J50a) et au niveau du serveur, ou dans la catégorie parente pour un salon rangé (règle de Discord) : `40112`, message « you can only allow or deny permissions you hold in this channel, its category or the server ». La visibilité du salon (`VIEW_CHANNEL`) et `MANAGE_ROLES` dans le salon restent exigées. Les SDK `sdk/ts` et `sdk/python` 0.3.0 couvrent les routes de J50a (voir leurs `CHANGELOG.md`).

## Bot officiel de l’instance : Nex (J51d-1)

Nex devient le bot officiel de l’instance, provisionné et lancé par `rcord-server`. Fiche de parité : `docs/parite/echo-vers-nex.md`.

### Désignation et provisionnement

- Clé `official_bot_application_id` de `instance_settings`. Au démarrage, sauf `RCORD_OFFICIAL_BOT_PROVISION=0`, `rcord-server` crée l’application « Nex » (propriétaire : le compte système `rcord`), son compte robot et ses intents si aucun bot n’est désigné, puis la désigne. Le jeton n’est stocké que haché en base ; en clair, il n’existe que dans `<RCORD_DATA_DIR>/official-bot/token` (fichier `0600`, dossier `0750` sous Unix, remplacé d’un bloc), jamais dans un argument ni dans un journal.
- `rcord-cli admin official-bot show | set <application_id> | clear | rotate-token`, utilisable serveur arrêté. `rotate-token` réécrit le fichier ; un Nex déjà lancé garde l’ancien jeton jusqu’à sa relance.
- Chaque serveur existant et chaque nouveau serveur reçoit Nex avec le rôle dédié de l’application : `VIEW_CHANNEL | SEND_MESSAGES | ATTACH_FILES | ADD_REACTIONS`, jamais `ADMINISTRATOR`. Intents : `GUILDS`, `GUILD_MEMBERS`, `GUILD_VOICE_STATES`, `GUILD_MESSAGES`, `DIRECT_MESSAGES`, `MESSAGE_CONTENT`. Un échec n’empêche jamais la création du serveur. Un propriétaire peut relever ce rôle : un redémarrage ne le rabaisse pas.
- Expulsion, bannissement ou désinstallation de Nex par le serveur : refus enregistré (`official_bot_optouts`), Nex n’y revient plus de lui-même. Une réinstallation manuelle (`POST /applications/{id}/install`) efface le refus et garde les permissions choisies.
- Objets `User` (`GET /users/{id}`, membres, `READY`) : `official: true` pour le seul compte robot désigné ; l’interface affiche le badge **OFFICIEL**.

### Lancement par `rcord-server`

- `RCORD_OFFICIAL_BOT_AUTOSTART` (actif par défaut ; `0` dans les serveurs de test et dans l’unité systemd, où `nex-rcord.service` prend le relais). Dossier de Nex : `RCORD_NEX_DIR`, sinon `bots/nex-rcord` près du dossier courant ou du binaire. Python 3.11 ou plus : `NEX_PYTHON`, puis `bots/nex-rcord/.venv`, puis `python3`, puis `python`.
- Le processus fils reçoit `RCORD_URL` (adresse locale du serveur) et `RCORD_BOT_TOKEN` par l’environnement seulement, plus `NEX_SUPERVISED=1`, `PYTHONPATH` vers `sdk/python` du dépôt, une liste blanche de variables du système et les `NEX_*` (sauf `NEX_TOKEN`).
- Relance après un arrêt inattendu : 1 s, puis le double à chaque échec, 5 min au plus, compteur remis à zéro après 10 min de bon fonctionnement. Arrêt de `rcord-server` (`SIGINT`, `SIGTERM`, Ctrl+C) : son entrée standard se ferme, Nex s’arrête proprement de lui-même ; il s’arrête aussi si `rcord-server` est tué d’office. Python ou Nex introuvable : avertissement dans le journal, le serveur démarre normalement.

### Messages privés du bot officiel

Exception réservée au bot désigné ; tout autre robot garde les règles de J50a et J50b (texte seul, `40048`).

- Une personne ouvre un MP avec Nex (`POST /users/@me/channels` `{ recipient_id }`) sans serveur commun, et y écrit du texte libre. Le blocage reste respecté (403).
- Nex ouvre un nouveau MP comme tout robot : `40106` sans serveur commun, `40107` blocage, `40108` MP fermés aux membres (`dm_privacy: friends_only`). Dans un MP qui existe déjà, le serveur commun n’est plus exigé ; `40107` et `40108` restent vérifiés à chaque envoi spontané (rappel, minuteur). Une réponse à une interaction que la personne vient de lancer ignore `40108`.
- `POST /dms/{id}/messages` (Nex) : embeds, composants et fichiers (`multipart`, `files[n]`, `attachment://`) permis ; autocollants, sondages et transferts refusés (400). 1 message par seconde et par conversation hors réponses.
- `GET /dms/{id}/commands` → `[AvailableCommand]` : les commandes globales de Nex (barre oblique) qui déclarent le contexte `bot_dm` ; liste vide dans tout autre MP, refus habituels pour qui n’en est pas membre.

### Commandes et interactions dans un MP

- `PUT /applications/{id}/commands` : champ `contexts` (`["guild"]` par défaut, `["guild", "bot_dm"]`, `["bot_dm"]`). Refus 400 : liste vide, doublon, contexte inconnu, `bot_dm` sur un menu contextuel ou sur une commande d’un serveur. Un robot autre que le bot officiel qui déclare `bot_dm` : `40048`.
- `POST /interactions` `{ type, channel_id: <id du MP>, … }` : commandes, composants (sur un message de Nex dans ce MP) et fenêtres. `default_member_permissions` ignoré dans un MP. Refus : 404 commande sans `bot_dm`, `40107` si la personne et Nex se bloquent (dans un sens ou l’autre), robot hors ligne comme dans un serveur.
- Réponses : publique (message du MP, rechargée par `GET /dms/{id}/messages`), éphémère (`DM_MESSAGE_CREATE` vers la seule personne, `app.ephemeral: true`, jamais stockée), différée puis `PATCH …/messages/@original`, mise à jour sur place (`update_message`), suivis, fenêtre (`modal`), fichiers. Les éphémères se mettent à jour sur place comme dans un serveur.

### IA locale de l’instance

- `GET /official-bot/ai` (bot officiel seulement, 403 sinon) → `{ enabled, endpoint?, model?, place?, ai_pause? }` : le réglage d’IA de l’instance (Panneau Admin) que `/ask` et `/recap ia` de Nex utilisent. Depuis J65b, `endpoint` et `model` ne sont donnés que si l’envoi est permis ; sinon `enabled` vaut `false` et `ai_pause` dit pourquoi (`awaiting_admin`, `unverified`). `place` : `machine`, `network` ou `external`. La réponse peut prendre 10 s, le temps de demander au moteur où il tourne. Jamais de clé dans la réponse ; Nex appelle le service avec la bibliothèque standard et la règle d’adresse de `/admin/instance-ai` : seule une adresse locale ou privée est acceptée (nom résolu puis épinglé, aucune redirection ni mandataire), 15 s au plus, réponse lue jusqu’à 64 Kio ; il explique l’absence d’IA quand `enabled` vaut `false`.

## Fonctions déplacées vers Nex et bot officiel dans l’interface (J51d-2)

Les fonctions d’absence, de statistiques, de résumé et d’IA passent à Nex ; les commandes que seul le client peut rendre deviennent des commandes intégrées (`docs/parite/commandes-natives.md`, `docs/parite/echo-vers-nex.md`, section 8).

- Routes retirées (404) : `/users/@me/afk`, `/users/@me/afk/mentions`, `/users/@me/stats`, `/channels/{id}/echo-stats`, `/guilds/{id}/echo-stats`, `/companion/ask`, `/companion/recap`, `/companion/status`, `/admin/companion-ai`. Code `40069` retiré, aussi des tables `ErrorCodes` des SDK TypeScript et Python.
- Routes renommées : `GET /instance/status` (même réponse) et `GET`/`PATCH /admin/instance-ai` (même corps, même fenêtre sudo) ; `rcord-cli admin instance-ai`.
- `GET /official-bot` (tout compte connecté) → `{ user, online }` : `user` est le compte robot désigné (`official: true`), `null` si l’instance n’en a pas ; `online` vrai si le robot a une connexion gateway ouverte, sans exiger de serveur commun. Aucune autre donnée de l’application. Le client s’en sert pour l’entrée épinglée « Nex » des messages privés, la visite d’accueil et l’état « injoignable » de la conversation.
- `GET /users/@me/export` : la section `echo` disparaît ; le reste de l’export est inchangé.
- Le nom `echo` n’est plus réservé (`40056`).
- Migration `0050` : un compte encore en absence retrouve sa présence d’avant, les tables `user_afk_mentions`, `user_afk` et `user_voice_stats` sont supprimées, les clés `companion_ai_*` de `instance_settings` deviennent `instance_ai_*` ; la description de l’application de Nex perd le mot « compagnon » (« aide, absences, minuteurs, modération et outils du serveur »). `rcord-server` copie la base dans `backups/pre-migration-0049-to-0050-<horodatage>.db` avant de l’appliquer ; `python -m nex_rcord migrate-echo --source <copie>` lit cette copie.

## Activités et applications embarquées (J52)

Référence complète, avec les corps, les limites et le pont `postMessage` : `activities.md`.

- `GET /activities/catalog` → `{ activities: [ActivityCatalogEntry] }` : activités natives (`rcord:whiteboard`, `rcord:watch`) puis applications approuvées (`app:<application_id>`, avec `entry_url` et `origin`).
- `GET /activities/active` → `{ sessions, channels, games? }` : les sessions de l’appelant, les résumés des salons qu’il voit et l’état de chaque jeu natif dont il est participant (`ActivityGameState`, vue propre à l’appelant).
- `GET /activities/results/{result_id}` → `{ result: GameResult | null, live }` : fiche de score d’un jeu natif (`null` si inconnue ou salon invisible).
- `GET /activities/{session_id}/pgn` → `{ pgn }` : partie d’échecs de la session (participant ou personne qui voit le salon) ; 404 sinon.
- `POST /channels/{id}/activities` et `POST /dms/{id}/activities` `{ activity_id, settings?, max_players?, replace? }` → `{ session, message_id }` : crée la session, l’appelant en devient l’hôte, et poste la carte d’invitation (message ordinaire de contenu `rcord://activity/<session_id>`). Droits : `VIEW_CHANNEL` et `SEND_MESSAGES` (texte) ou `CONNECT` et présence dans le salon (vocal), `require_participation`. Refus : `40115` salon vocal déjà occupé (`replace: true` pour l’hôte en place ou un modérateur `MANAGE_CHANNELS`), `40117` hors du salon vocal, `40118` activité indisponible, `40120` trop de sessions, 400 dans une conversation secrète.
- `GET /activities/{session_id}` → `{ session, joined }` : état d’une carte (`session: null` si close ou invisible).
- `POST /activities/{session_id}/join` `{ role, ready? }` → `ActivitySession` (`40116` complet) ; `POST …/leave` → 204.
- `PATCH /activities/{session_id}/settings` (hôte) `{ settings?, max_players?, state?, host_id? }` → `ActivitySession`.
- `POST /activities/{session_id}/invite` (participant) → `{ session, message_id }`.
- `DELETE /activities/{session_id}` (hôte ou modérateur `MANAGE_CHANNELS`) → 204.
- `POST /activities/{session_id}/authorize` `{ shown? }` (participant d’une session `app:*`) → `{ code, expires_in }` : code de 60 s à usage unique. `shown` `{ name, entry_url }` est ce que le bandeau montrait : s’il ne correspond plus, 403 `40183` et aucun code.
- `POST /activities/codes/exchange` (jeton de robot de l’application) `{ code }` → `ActivityIdentity` ; `40121` sinon.
- Jeux natifs : `40122` refuse de passer en spectateur pendant une manche où l’on joue, et tout `PATCH …/settings` qui touche `settings`, `max_players` ou `state` (les options d’un jeu se règlent par l’action `configure` du gateway).
- `PATCH /applications/{id}/activity` (propriétaire) `{ entry_url?, description?, max_players?, enabled? }` → `Application` (champ `activity` : `entry_url`, `origin`, `description`, `max_players`, `enabled`, `approval`, `reviewed_at`). Adresse refusée `40119` : pas `https://`, identifiants, fragment, port, adresse IP, nom privé ou résolution non publique.
- `GET /admin/activity-apps` → `{ applications, frame_origins }` ; `PUT /admin/activity-apps/{id}` `{ approved }` (fenêtre sudo) → la même liste à jour. Une révocation ferme les sessions de l’application et retire son origine de `frame-src`.

## Compte v2 : e-mail, mot de passe oublié, nom d’utilisateur, passkeys, QR Code (J55)

`GET /instance` ajoute `email_enabled`, `passkeys_enabled`, `webauthn_rp_id`, `webauthn_origin`, `username_cooldown_days` et `qr_login_enabled`. `GET /users/@me/account` ajoute `email`, `email_verified`, `pending_email`, `username_changed_at`, `username_available_at` et `passkey_count` ; l’adresse n’apparaît jamais dans `User`, `USER_UPDATE` ni le Gateway. L’export RGPD ajoute l’e-mail et la liste des passkeys (sans clé publique).

Les routes sous « confirmation récente » acceptent `password` dans le corps ou une fenêtre sudo ouverte ; sans l’un ni l’autre, 403 `40058`.

- `PATCH /users/@me/username` `{ username, password? }` → `{ user, username_changed_at, next_change_at }` ; 400 `40123` `{ code, message, next_change_at }` pendant le délai (`RCORD_USERNAME_COOLDOWN_DAYS`, 7 par défaut) ; nom pris, invalide ou réservé (`40056`) refusé. Diffuse `USER_UPDATE`.
- `PUT /users/@me/email` `{ email, password? }` → 202 : normalise (espaces, minuscules), pose `pending_email` et envoie un lien de 30 min ; une adresse prise répond de même sans envoi. `40130` adresse invalide, `40125` instance sans SMTP.
- `POST /users/@me/email/resend` → 202 (débit limité). `DELETE /users/@me/email` `{ password? }` → 204.
- `POST /auth/email/verify` `{ token }` → 204 ; `40124` lien déjà servi, expiré ou inconnu. L’ancienne adresse vérifiée est prévenue.
- `POST /auth/password-reset/request` `{ email }` → 202, réponse identique que l’adresse existe ou non (débit limité par IP et par adresse).
- `POST /auth/password-reset/confirm` `{ token, new_password }` → 204 : jeton de 20 min à usage unique, règles de l’inscription, toutes les sessions révoquées (Gateway, voix et relais coupés), appareils de confiance oubliés, alerte de sécurité ; la double authentification et les passkeys restent.
- `GET /auth/passkeys` → `PasskeyInfo[]` (`id`, `label`, `algorithm`, `transports`, `created_at`, `last_used_at`).
- `POST /auth/passkeys/register/start` (confirmation récente) → `{ publicKey, origin }` (options de création : `residentKey` et `userVerification` requis, `attestation: "none"`, algorithmes −7, −8, −257) ; `40126` à 10 passkeys.
- `POST /auth/passkeys/register/finish` `{ label, credential }` → `PasskeyInfo` ; `40127` vérification refusée.
- `DELETE /auth/passkeys/{id}` `{ password? }` (confirmation récente) → 204, alerte de sécurité.
- `POST /auth/passkeys/login/start` → `{ publicKey, origin }` ; `POST /auth/passkeys/login/finish` `{ credential, device_token? }` → `Session` ; compte banni, suspendu ou désactivé refusé comme `/auth/login` ; `40128` compteur de signature non croissant (clé clonée, alerte).
- `POST /auth/sudo/passkey/options` → `{ publicKey, origin }` ; `POST /auth/sudo/passkey` `{ credential }` → `{ sudo_until }`.
- `POST /auth/qr/start` → `{ challenge_id, qr_token, qr_uri, poll_secret, expires_at }` (2 min ; `qr_uri` = `rcord://qr-login/<qr_token>`, sans `poll_secret`).
- `POST /auth/qr/poll` `{ challenge_id, poll_secret }` → `{ state, expires_at, session? }` (`pending`, `scanned`, `approved`, `cancelled`, `expired`) ; la session n’est rendue qu’une fois. `POST /auth/qr/withdraw` (mêmes champs) → 204.
- `POST /auth/qr/scan` `{ qr_token }` (connecté) → `{ challenge_id, requester: { ip_addr, user_agent, browser }, expires_at }` ; `POST /auth/qr/approve` et `POST /auth/qr/cancel` `{ challenge_id }` → 204, une seule fois ; `40129` code expiré ou déjà servi.


## Identité : tags de serveur, cosmétiques, badges et sons d’entrée (J56)

Migration `0057_j56_identity_cosmetics.sql`, non destructive : colonnes ajoutées à `users`, `guild_member_profiles` et `guilds`, tables `custom_decorations` et `entrance_sounds` ; aucun identifiant de cosmétique existant n’est renommé ni retiré.

### Tag de serveur

- `GET /guilds/{id}/tag` (membre) : `GuildTag` `{ text, badge, color }` ou `null`. `color` est un entier `0xRRGGBB`.
- `PUT /guilds/{id}/tag` (`MANAGE_GUILD`) : corps `{ text, badge, color }`. `text` : 2 à 4 caractères `[A-Za-z0-9]` ; `badge` : un des 20 identifiants `shield`, `flame`, `bolt`, `star`, `gamepad`, `crown`, `leaf`, `code`, `heart`, `moon`, `sun`, `diamond`, `anchor`, `rocket`, `music`, `paw`, `flower`, `wave`, `mountain`, `hexagon` ; `color` : chaîne `#RRGGBB`. 400 sinon. 10 modifications par serveur et par 10 minutes (429). Journal d’audit `guild_tag_update`. Diffuse `GUILD_UPDATE` avec la clé `tag`, puis `USER_UPDATE` pour chaque porteur.
- `DELETE /guilds/{id}/tag` (`MANAGE_GUILD`) : retire le tag et le tag porté par tous les membres (`active_tag_guild_id` remis à `NULL`), journal `guild_tag_delete`, `GUILD_UPDATE` avec `tag: null` et `USER_UPDATE` pour chaque ancien porteur.
- `GET /guilds/{id}/tag-card` (toute session, 60 par minute) : `TagCard` `{ text, badge, color, private, guild? }`. `guild` (`{ id, name, icon_url, member_count, member, joinable }`) n’est rempli que pour un membre, ou pour un serveur découvrable dont le lecteur n’est pas banni ; sinon `private: true` et rien d’autre que le badge, le texte et la couleur. 404 quand le serveur n’a pas de tag.
- `GET /users/@me/tags` : `WearableTag[]` `{ guild_id, guild_name, tag }`, les serveurs dont on est membre et qui ont un tag.
- `PATCH /users/@me/profile` accepte `active_tag_guild_id` (identifiant, ou `null` pour ne plus en porter). Un serveur dont on n’est pas membre ou sans tag : 400. Le tag porté est retiré automatiquement au départ, à l’expulsion, au bannissement, à la suppression du tag et à la suppression du serveur, avec un `USER_UPDATE`.
- `DELETE /admin/guilds/{id}/tag` (administrateur de l’instance, confirmation sudo) : réinitialise un tag abusif ; journal d’audit du serveur `guild_tag_delete` avec la raison « instance administration », journal de sécurité de l’instance.

### Cosmétiques du profil

`PATCH /users/@me/profile` gagne les champs suivants, à trois états sauf `badge_layout` (absent : inchangé ; `null` : retiré ; valeur : posée) :

- `profile_frame` : `gilded`, `double`, `ornate`, `neon_line`, `dotted`, `engraved` ;
- `display_name_style` : `{ font, color?, gradient? }`, `font` parmi `default`, `mono`, `serif`, `condensed`, `rounded` ; `color` et `gradient` en `#RRGGBB`, `gradient` seulement avec `color` ;
- `custom_decoration_id` : une décoration de l’instance (400 si elle n’existe pas). Avec `avatar_decoration` non nul dans le même corps : 400. Poser `avatar_decoration` retire la décoration d’instance, et inversement ;
- `badge_layout` : `{ order, hidden }` (absent : inchangé ; `{ order: [], hidden: [] }` rétablit l’ordre par défaut et réaffiche tout), identifiants de badges personnels seulement (`guild_supporter`, `active_developer`, `long_time_member`, `founder`, `pioneer`, `seniority`, `voice_hours`, `stream_hours`, `game_hours`, `game_wins`). Les badges `system`, `official`, `bot`, `instance_admin` et `guild_moderator` sont refusés (400) : ils restent toujours affichés, en tête. Le propriétaire reçoit `badge_layout` et voit tous ses badges ; les autres reçoivent les badges dans l’ordre choisi, sans les masqués ;
- `entrance_sound` : `{ builtin }` ou `{ sound_id }`, ou `null`. Un son de serveur dont on n’est pas membre : 400.

`cosmetics` (dans `User`, `USER_UPDATE` et les profils) gagne `profile_frame`, `display_name_style` (`color` et `gradient` en entiers), `custom_decoration` (`{ id, url, still_url, animated }`) et `tag` (`ActiveTag` `{ guild_id, text, badge, color }`). Le client n’accepte une adresse de décoration que sous la forme `/api/v1/decorations/{id}/image` ou `/still`. La résolution reste « surcharge du serveur, sinon profil principal, sinon défaut » ; la surcharge disparaît avec la ligne de membre.

L’export des données personnelles (`GET /users/@me/export`) contient ces champs, le tag porté, la disposition des badges, les sons d’entrée et les surcharges de profil de chaque serveur (`server_profile`).

### Décorations de l’instance

- `GET /decorations` (toute session) : `DecorationAsset[]` `{ id, name, url, still_url, animated, width, height, created_at }`, 64 au plus.
- `GET /decorations/{id}/image` et `/still` (publics, `X-Content-Type-Options: nosniff`) : le fichier envoyé et sa première image en PNG.
- `POST /admin/decorations` (administrateur, sudo) : `multipart/form-data`, champs `name` (1 à 32 caractères sans caractère de contrôle) et `file`. Le type est lu dans les octets (signature PNG, `GIF87a`, `GIF89a`), jamais dans l’extension ni l’en-tête : 512 Kio, 512 × 512 pixels et 64 images au plus, décodage borné en mémoire. 201 et la décoration ; 400 pour un fichier refusé, 403 pour un non-administrateur.
- `DELETE /admin/decorations/{id}` (administrateur, sudo) : supprime les deux fichiers, remet `custom_decoration_id` à `NULL` chez les porteurs et leur envoie `USER_UPDATE`.
- Les routes `/admin/…` sont inscrites au journal de sécurité de l’instance (réussites et refus).

### Son d’entrée

- Global : `entrance_sound` de `PATCH /users/@me/profile`. Par serveur : `PATCH /guilds/{id}/members/@me` avec `entrance_sound` (seul ou avec d’autres champs) ; `GET` et `PATCH` de cette route renvoient `entrance_sound` (`{ builtin?, sound_id?, guild_id?, name }` ou `null`).
- À l’arrivée dans un salon vocal (`kind: voice`, jamais une conférence ni un auditeur de conférence ; rcord n’a pas de salon AFK), le serveur choisit le son du serveur, sinon le son global, et ne le joue que si l’arrivant a `USE_SOUNDBOARD` et `SPEAK` dans ce salon, n’est pas mis en sourdine par le serveur, et n’a pas joué de son d’entrée depuis 30 secondes. Un son de serveur supprimé ou d’un autre serveur est ignoré sans erreur.
- Nouvelle permission `USE_SOUNDBOARD` (`1 << 23`), propre aux salons et présente dans les permissions de départ. `ALL` vaut désormais `(1 << 24) - 1`. La migration la donne à tout rôle qui avait `SPEAK`, et un modèle de serveur antérieur qui ne la connaît pas la donne à chaque rôle doté de `SPEAK`. Jouer un son du soundboard la demande aussi.

### Réglages synchronisés

`ui` de `GET` et `PATCH /users/@me/settings` gagne `app_icon` (`classic`, `aurora`, `ember`, `forest`, `night`, `petal`) et `typing_indicator` (`dots`, `wave`, `bar`, `keyboard`) ; toute autre valeur : 400. L’icône change le favicon (`/icons/app/{id}.svg`) et, dans `rcord.exe`, l’icône de la fenêtre et de la zone de notification (commande Tauri `set_app_icon`, choix gardé dans `desktop.json` et réappliqué au démarrage).

## Messages programmés, salons Spoiler et salons Médias (J58a)

Migration `0059_j58a_scheduled_spoiler_media.sql` : table `scheduled_messages (id, author_id, guild_id, channel_id, dm_id, content, reply_to, mention_replied, silent, send_at, retry_at, status, failure, message_id, claimed_at, created_at, updated_at)` (exactement un de `channel_id` et `dm_id`, contenu de 4 000 caractères au plus, statut `pending`, `sending`, `sent`, `failed` ou `canceled`, cascade vers l’auteur) ; colonne `scheduled_message_id` d’`attachments` (réservation d’un fichier) ; colonnes `default_spoiler` de `channels`, `spoiler` de `messages`, `media` et `require_tag` de `forum_channels`. Migration `0060_j58a_spoiler_surfaces.sql` : colonnes `spoiler` de `message_forwards` et `message_spoiler` de `reports` (0 ou 1 par `CHECK`, 0 pour les lignes existantes).

### Messages programmés

- `POST /scheduled-messages` : `{ channel_id | dm_id, content, attachment_ids?, reply_to?, mention_replied_user?, silent?, send_at }`. `send_at` (secondes Unix) entre 1 minute et 30 jours à partir de maintenant, sinon 400 `40135`. Salon : `VIEW_CHANNEL` et `SEND_MESSAGES` (plus `ATTACH_FILES` avec des fichiers), salon à chat textuel seulement (un forum ou un salon Médias répond 400 comme un envoi direct), réponse à un message du même salon. Conversation : membre, destinataire non bloqué ; conversation secrète : 400 `40136`. Les fichiers sont des envois en attente de l’appelant ; ils sont réservés au message (leur taille reste comptée sur le quota) et ne peuvent servir à rien d’autre. Un préfixe `@silent` rend le message silencieux. Au-delà de 25 messages `pending` ou `sending` par compte (`RCORD_SCHEDULED_MESSAGES_MAX`, de 1 à 100) : 400 `40134`. 30 créations, modifications ou suppressions par minute et par compte. Émet `SCHEDULED_MESSAGE_CREATE` vers les seules connexions de l’auteur.
- `GET /scheduled-messages` : les messages programmés de l’appelant, 200 au plus : ceux en attente par échéance, puis les réglés du plus récent au plus ancien (envoyés et annulés gardés 7 jours, échecs gardés 30 jours). `GET /scheduled-messages/{id}` : 404 pour celui d’un autre compte.
- `PATCH /scheduled-messages/{id}` : `content`, `attachment_ids` (remplace la liste ; les fichiers retirés sont effacés), `silent`, `send_at` (mêmes bornes). Seulement en `pending`, sinon 400 `40137`. Les droits sur la destination sont revérifiés. Émet `SCHEDULED_MESSAGE_UPDATE`.
- `DELETE /scheduled-messages/{id}` : un message `pending` passe à `canceled` (réponse : le message, fichiers effacés et quota rendu, `SCHEDULED_MESSAGE_UPDATE`) ; un message envoyé, annulé ou en échec est retiré de la liste (204, `SCHEDULED_MESSAGE_DELETE` `{ id }`) ; `sending` : 400 `40137`.
- `POST /scheduled-messages/{id}/send` : envoie tout de suite un message `pending` avec les mêmes contrôles qu’à l’échéance ; un mode lent en cours répond 429 avec `Retry-After` et le message reste en attente.
- À l’échéance (contrôle toutes les 5 secondes), le serveur envoie le message par le chemin ordinaire : `VIEW_CHANNEL`, `SEND_MESSAGES`, `ATTACH_FILES`, exclusion temporaire, bannissement, règlement du serveur, blocage, mode lent, AutoMod et droits de mention sont vérifiés à ce moment, comme pour un envoi direct. Un mode lent repousse l’envoi tant que le retard reste sous 15 minutes. Le compte de l’auteur est revérifié lui aussi : un compte suspendu par l’administration de l’instance (ou supprimé) n’envoie rien, puisqu’il ne pourrait pas écrire directement. Un refus donne `status: "failed"` et `failure` parmi `unavailable`, `permission`, `timed_out`, `screening`, `dm_refused`, `slowmode`, `automod`, `secret`, `invalid`, `internal`, `suspended` ; les fichiers sont alors effacés et le quota rendu. Si le message cité a été supprimé entre-temps, le message part quand même : `reply_to` garde l’identifiant du message disparu, que l’interface affiche comme toute réponse à un message supprimé (« Message d’origine indisponible »), et personne n’est notifié au titre de la réponse ; s’il ne reste aucune trace du message en base, la réponse part sans référence. Un envoi réussi donne `status: "sent"` et `message_id`.
- Redémarrage du serveur : un message dont l’échéance date de moins de 15 minutes part au démarrage ; au-delà, il passe en échec `missed` (« échéance manquée ») ; un envoi resté `sending` plus de 2 minutes passe en `interrupted`.
- Export des données : `scheduled_messages` (`id`, destination, `content`, `attachment_names`, `send_at`, `status`, `failure`, `message_id`, dates), tous les messages programmés gardés, sans la borne de 200 de `GET /scheduled-messages`. La suppression du compte efface ses messages programmés et leurs fichiers réservés.
- Les robots n’ont ni ces routes ni ces événements.

### Salons Spoiler

- `PATCH /channels/{id}` accepte `default_spoiler` (booléen) sur un salon texte, un forum ou un salon Médias (`MANAGE_CHANNELS`, 400 sur un autre type) ; le changement est inscrit au journal d’audit (`channel_update`) et diffusé par `CHANNEL_UPDATE`. `Channel.default_spoiler` est renvoyé partout où un salon l’est.
- Un message posté dans un salon Spoiler (salon, fil, publication, message d’application, annonce suivie, alerte AutoMod) porte `spoiler: true` et ses fichiers `spoiler: true`. Le marquage est fixé à l’envoi : désactiver le réglage ne démasque pas les anciens messages.
- Aucune fuite : la notification push, le rappel, la boîte de réception, l’extrait de publication de forum et l’aperçu d’une réponse affichent « Spoiler » ; la recherche trouve le message mais le rend masqué.
- Transfert d’un message voilé : l’instantané `forwarded` garde le texte tel quel dans `content` et porte `spoiler: true` (absent sinon) ; les fichiers recopiés sont marqués spoiler. Le voile est ce drapeau, pas une syntaxe dans le texte : le client n’affiche rien de `content` avant le choix du lecteur. Transférer à son tour un transfert garde le drapeau, et le pose si le transfert a été posté dans un salon Spoiler ; une annonce suivie passe par le même instantané. Les transferts enregistrés avant la migration `0060` gardent leur ancienne forme (texte échappé entre `||`, sans drapeau) et restent voilés par l’analyseur du client.
- Partout où le texte, un nom de fichier ou un lien d’un message voilé sort du message, l’objet qui le porte est marqué : `spoiler: true` sur le message (historique, message seul, épingles, recherche, mentions, signets, fils, publications, annonces suivies, `MESSAGE_CREATE`, `MESSAGE_UPDATE`), sur l’instantané `forwarded`, sur chaque message et chaque fichier de l’export (`GET /users/@me/export` : `messages[].spoiler`, `attachments[].spoiler`), et `message_spoiler: true` sur un signalement. Une alerte AutoMod est un message `spoiler: true` dès que le salon du message filtré, le salon du journal ou l’instantané transféré filtré est voilé ; dans ce cas, l’entrée `automod_block_message` du journal d’audit n’a pas de `matched`.

### Salons Médias

- `POST /guilds/{id}/channels` accepte `kind: "media"`. Un salon Médias est un forum (`forum_channels.media = 1`) : mêmes routes `/channels/{id}/forum…`, tags, archivage et publications commentables.
- `POST /channels/{id}/forum/posts` dans un salon Médias exige au moins une image ou une vidéo parmi les fichiers (400 `40138` sinon) ; le titre est facultatif : à défaut, la première ligne non vide du texte, sinon le nom du premier fichier image ou vidéo (extension comprise), sinon « Publication », coupé à 100 caractères ; le titre déduit est aussi « Publication » quand cette première ligne contient `||` ou quand ce premier fichier est marqué spoiler ; dans un salon Médias marqué Spoiler, un titre laissé vide devient toujours « Publication », pour que ni la légende ni le nom du fichier ne s’affichent hors du voile. La liste `attachment_ids` est dédoublonnée et bornée à 10 avant toute recherche (400 au-delà).
- `PATCH /channels/{id}/forum` accepte `require_tag` (forums et salons Médias, `MANAGE_CHANNELS`, audité) : une publication sans tag est alors refusée (400 `40139`) à la création, et un membre qui n’est pas modérateur ne peut plus retirer tous les tags d’une publication.
- Une publication de salon Médias porte `cover` (la première image ou vidéo, avec `thumb_url`), `media_count` et `spoiler`.

## Super Réactions (J58b)

Migration `0061_j58b_super_reactions.sql` : `message_reactions` et `dm_message_reactions` sont reconstruites avec une colonne `burst` (0 ou 1, `CHECK`) et la clé primaire `(message_id, user_id, emoji, burst)`, les lignes existantes étant recopiées dans leur ordre (`burst = 0`) ; tables `super_reaction_uses (id, user_id, guild_id, used_at)` (un ajout de Super Réaction par ligne, effacée une heure après par le balayage périodique du serveur) et `guild_super_reactions (guild_id, per_hour)` (limite abaissée par un serveur, 0 à 500).

- `PUT /channels/{id}/messages/{id}/reactions/{emoji}?burst=true` et `PUT /dms/{id}/messages/{id}/reactions/{emoji}?burst=true` ajoutent une Super Réaction. Elle coexiste avec la réaction ordinaire du même emoji par la même personne : chacune se compte à part. Sans `burst` (ou `burst=false`), rien ne change par rapport à avant J58b. `DELETE` avec le même paramètre ne retire que la sorte désignée. La limite de 20 emojis différents par message compte les emojis, pas les sortes.
- Réponse et compteurs : chaque entrée de `reactions` vaut `{ emoji, count, count_details: { normal, burst }, me, me_burst }` ; `me` vise la réaction ordinaire de l’appelant, `me_burst` sa Super Réaction.
- Limite : `RCORD_SUPER_REACTIONS_PER_HOUR` (20 par défaut, 0 à 500) Super Réactions par personne et par heure glissante, tous salons, serveurs et messages privés confondus ; un serveur peut abaisser sa propre limite. Au-delà : 400 `40140` (« the hourly super reaction limit is reached »). Retirer une Super Réaction ne rend pas l’unité. Limite effective nulle (instance à 0, ou serveur à 0) : 403 `40141`. Un robot qui demande `burst=true` reçoit 403 `40141` ; il lit le champ partout.
- `GET …/reactions/{emoji}?burst=true` → `{ emoji, count, users, burst: true }` : les personnes qui ont mis cette Super Réaction ; sans le paramètre, celles de la réaction ordinaire. `GET /channels/{id}/messages/{id}/reactions` et `GET /dms/{id}/messages/{id}/reactions` renvoient une entrée par emoji et par sorte, `burst` à `true` pour les Super Réactions.
- `GET /users/@me/super-reactions?guild_id=` (comptes humains seulement, 401 pour un robot ; 404 si l’appelant n’est pas membre du serveur) → `{ limit, used, remaining, scope, reset_at, instance_limit, guild_limit }` : `scope` vaut `guild` quand la limite du serveur est la plus contraignante, `instance` sinon ; `reset_at` (secondes Unix) est l’instant où la plus ancienne Super Réaction comptée sort de la fenêtre, `null` si aucune n’est comptée.
- `GET /guilds/{id}/super-reactions` (membre, 404 sinon) → `{ guild_id, per_hour, instance_limit, effective }` ; `per_hour` vaut `null` quand le serveur suit la limite de l’instance.
- `PUT /guilds/{id}/super-reactions` (`MANAGE_GUILD`, 403 sinon ; comptes humains seulement) avec `{ per_hour }` : entier de 0 à la limite de l’instance (400 au-delà), ou `null` pour revenir à la limite de l’instance. Dix changements par minute au plus par personne (429). Le changement émet `GUILD_SUPER_REACTIONS_UPDATE` et inscrit une entrée `guild_update` au journal d’audit (`changes.super_reactions_per_hour` : `old`, `new`).
- Nouveaux codes : 40140 limite horaire atteinte, 40141 Super Réactions indisponibles (désactivées ou demandées par un robot).
- Rôles par réaction (J58-fix-a) : une réaction ordinaire et une Super Réaction du même emoji par la même personne ne donnent le rôle qu’une fois, même ajoutées au même instant ; retirer l’une garde le rôle tant que l’autre reste, retirer les deux le retire. Chaque ajout ou retrait compte, dans sa propre transaction `BEGIN IMMEDIATE`, les sortes qui restent (`reactions::add_counted`, `remove_counted`) : seul le passage de 0 à 1 déclenche l’ajout, seul le passage à 0 déclenche le retrait ; l’automatisation relit ensuite l’état sous un verrou par message, personne et emoji avant d’agir.

## Groupes inactifs, alertes de connexion et résumés de conversations (J58c)

Migration `0062_j58c_social_summaries.sql` : colonne `group_event` de `dm_messages` (`NULL` ou `leave`, `CHECK`) ; table `user_online_alerts (user_id, friend_id, created_at)` (clé `(user_id, friend_id)`, `CHECK (user_id <> friend_id)`, cascade vers les deux comptes) ; colonnes `friend_online_alerts` et `missed_digest` de `user_ui_preferences` (0 ou 1, 1 par défaut) ; `guilds.summaries_enabled` (0 par défaut) et `channels.summaries_disabled` (0 par défaut) ; tables `channel_summaries`, `channel_summary_cursors` (dernier message examiné par salon) et `channel_summary_reports` (un signalement par membre et par résumé) ; deux déclencheurs marquent périmé (`stale = 1`) un résumé dont un message couvert est modifié, supprimé, voilé ou déplacé.

### Quitter des groupes

- `DELETE /dms/{id}/recipients/@me` publie désormais dans le groupe un message `group_event: "leave"` dont `content` est le nom affiché de la personne qui part (son nom d’utilisateur à défaut) ; `?silent=true` part sans rien publier. Ce message est diffusé par `DM_MESSAGE_CREATE` aux membres restants, apparaît dans l’historique, mais ne compte ni comme non-lu (`unread_count`, `last_message_id` des états de lecture), ni comme activité (nettoyage, ordre de la liste, réouverture d’une conversation fermée) ; il n’est ni poussé, ni cherché par `/dms/search`, ni exporté. Il n’accepte aucune action : modification, suppression, réaction, épinglage, réponse (y compris programmée) et transfert répondent 400. Retirer un autre membre (propriétaire) ne publie rien, comme avant. La règle de transfert de propriété ne change pas. La suppression du compte de la personne partie remplace ce nom par « Utilisateur supprimé » dans tous ses messages de départ (index de recherche compris).
- `GET /users/@me/inactive-groups?days=` (7 à 365, 30 par défaut, 400 sinon ; 30 appels par minute) → `{ days, group_count, groups: [{ id, name, icon_url, owner_id, recipients, last_activity_at }] }` (`group_count`, depuis J58-fix-c : nombre de tous les groupes de l’appelant, listés ou non, pour « Il vous en restera N ») : les groupes de l’appelant sans message ordinaire depuis `days` jours (`last_activity_at` en millisecondes : dernier message ordinaire, création du groupe à défaut), du plus ancien au plus récent.
- `POST /users/@me/groups/leave` `{ group_ids, silent? }` : 1 à 100 identifiants (400 sinon), doublons ignorés ; 10 appels par 10 minutes. Chaque groupe est quitté par le chemin de `DELETE /dms/{id}/recipients/@me`, dans sa propre transaction. Réponse `{ left: [id], failed: [{ id, reason }] }`, `reason` parmi `not_found` (inconnu ou pas membre), `not_group` (conversation à deux) et `failed` ; un échec n’arrête pas les suivants.

### Alertes de connexion des amis

- `GET /users/@me/online-alerts` → identifiants des amis suivis. `PUT` et `DELETE /users/@me/online-alerts/{user_id}` ajoutent ou retirent un ami et renvoient la liste à jour : 400 pour soi-même ou pour une personne qui n’est pas un ami accepté, 400 au-delà de 100 amis suivis, 404 pour un compte inconnu ; 60 changements par minute. Chaque changement émet `ONLINE_ALERTS_UPDATE` vers les seules connexions de l’appelant ; `READY` porte `online_alerts`. La liste ne sort jamais vers la personne suivie : aucun événement, aucune réponse ni aucun export ne la lui montre. Retrait d’ami, blocage et suppression de compte effacent le suivi dans les deux sens.
- Préférences : `ui.friend_online_alerts` (interrupteur général, `true` par défaut) et `ui.missed_digest` (bandeau « Ce que vous avez manqué », `true` par défaut) dans `GET`/`PATCH /users/@me/settings`.
- Quand un ami suivi devient visible (connexion sans Invisible, ou passage d’Invisible à un statut visible), le serveur prévient chaque personne qui le suit : `FRIEND_ONLINE` `{ user_id }` vers ses connexions si elle en a, sinon une notification poussée (« … est en ligne », lien `/channels/@me`). Rien n’est envoyé si l’interrupteur général est coupé, si la personne prévenue est en Ne pas déranger, en sourdine générale ou au niveau « Rien », ni pendant les 2 premières minutes après le démarrage du serveur, ni quand l’ami revient moins de 2 minutes après être passé hors ligne ; une alerte au plus toutes les 10 minutes par ami et par personne. Le mode streamer est appliqué par le client pour `FRIEND_ONLINE`, et par le serveur pour la notification poussée depuis J58-fix-a (voir « Web Push »).
- Export (`GET /users/@me/export`) : `online_alerts` (même forme que `close_friends`), pour la personne qui suit seulement.

### Résumés de conversations

- `PATCH /guilds/{id}/summaries` `{ enabled }` (`MANAGE_GUILD`, 403 sinon ; 10 changements par minute) → la guilde. Activer exige l’IA de l’instance configurée (activée, adresse et modèle), sinon 400 `40143` ; seuls les messages de la dernière fenêtre (`summary_window_minutes`) avant l’activation peuvent entrer dans un résumé, rien de plus ancien n’est envoyé à l’IA. Désactiver supprime tous les résumés de la guilde et émet `CHANNEL_SUMMARIES_UPDATE` pour chaque salon qui en avait. Inscrit `guild_update` au journal d’audit (`changes.summaries_enabled`) et émet `GUILD_UPDATE` ; `Guild.summaries_enabled` est renvoyé partout où une guilde l’est.
- Salons 18+ (défauts du lot 6) : leur texte ne part à l’IA que si le serveur l’a choisi. `GET /guilds/{id}/summaries` (`MANAGE_GUILD`) → `{ guild_id, enabled, adult_rooms, updated_at }` ; `PUT` avec `{ adult_rooms, updated_at }` règle « Résumer aussi les salons 18+ », éteint au départ ; `Channel.adult_summaries: true` (absent sinon) le dit sur chaque salon 18+, donc seulement aux personnes qui voient ce salon ; l’interface n’y montre « Sujets récents » que dans ce cas. 403 `40183` si le réglage a changé depuis la lecture, 400 si les résumés du serveur sont éteints, 403 `40170` pour un compte protégé, en lecture comme en écriture : ni ce réglage ni sa ligne du journal d’audit ne lui sont montrés. Allumer ne prend que les messages écrits ensuite ; éteindre supprime les résumés des salons 18+ et émet `CHANNEL_SUMMARIES_UPDATE` pour chacun. Chaque changement émet `GUILD_UPDATE`, qui ne dit rien de ce réglage, et `CHANNEL_UPDATE` pour chaque salon texte 18+ ; il s’inscrit au journal d’audit (`changes.summaries_adult_rooms`). Éteindre ou rallumer les résumés du serveur remet ce réglage à éteint ; la restauration d’une sauvegarde aussi, avec les résumés qu’il avait permis. Sans lui, `GET /channels/{id}/summaries` répond `channel_off` pour un salon 18+. L’autorisation est relue juste avant l’envoi à l’IA et juste avant l’enregistrement. C’est la marque 18+ du salon lui-même qui compte : une catégorie n’en porte pas, et les fils ne sont jamais résumés.
- `PATCH /channels/{id}` accepte `summaries_disabled` (salon texte seulement, 400 sinon ; `MANAGE_CHANNELS`). Couper les résumés d’un salon, ou le passer en salon Spoiler, supprime ses résumés ; les rétablir reprend aux messages de la dernière fenêtre. Marquer un salon 18+ supprime aussi ses résumés, sauf si le serveur résume les salons 18+ ; un salon qui n’est plus 18+ n’est résumé qu’à partir des messages écrits ensuite, quel que soit l’ordre des réglages (résumés du salon ou du serveur coupés puis rétablis, salon Spoiler). Éteindre « Résumer aussi les salons 18+ » supprime aussi les résumés écrits avant qu’un salon cesse d’être 18+. `Channel.summaries_disabled` est renvoyé partout où un salon l’est.
- `GET /channels/{id}/summaries?before=&after=&limit=` (`limit` de 1 à 25, 10 par défaut ; 60 lectures par minute) → `{ state, topics, has_more, moderator, window_minutes, burst_messages }`. `VIEW_CHANNEL` est vérifié à chaque lecture comme pour l’historique (404 hors de la guilde, 403 sans la permission ; rcord n’a pas de permission d’historique séparée). `state` : `active`, `unavailable` (IA non configurée), `guild_off`, `channel_off`, `spoiler` ou `unsupported` (salon qui n’est pas un salon texte, message privé) ; `topics` n’est rempli qu’en `active`. Un sujet vaut `{ id, guild_id, channel_id, topic, summary, first_message_id, last_message_id, message_count, participant_count, model, created_at, started_at, ended_at, reported? }` ; `report_count` n’est donné qu’aux modérateurs (`MANAGE_MESSAGES`, `moderator: true`). Un résumé périmé n’est jamais servi. Un message privé répond `unsupported` à ses membres (404 aux autres) ; une conversation secrète répond 400 `40142`.
- `POST /channels/{id}/summaries/{summary_id}/report` → `{ withdrawn, reports }` : un signalement par membre (un second ne compte pas) ; trois signalements, ou celui d’un modérateur, retirent le résumé. `DELETE /channels/{id}/summaries/{summary_id}` (`MANAGE_MESSAGES`) le retire tout de suite. 20 signalements ou retraits par 10 minutes. Un retrait est inscrit au journal d’audit (`channel_update`, `changes.summary_withdrawn` : `id`, `reports`), sans le sujet ni le résumé : le journal se lit avec `VIEW_AUDIT_LOG`, sans `VIEW_CHANNEL` sur le salon. La réponse d’un signalement donne à son auteur le total atteint ; la liste ne montre `report_count` qu’aux modérateurs. Toute création, régénération ou suppression émet `CHANNEL_SUMMARIES_UPDATE`.
- Tâche de fond (toutes les 30 s ; par passage, 8 résumés périmés, puis jusqu’à 256 salons examinés et 16 appels à l’IA pour des rafales nouvelles, un salon qui attend la fin de sa conversation ne prenant pas d’appel) : dans un salon texte d’une guilde qui a activé les résumés, hors salon Spoiler et salon exclu, une rafale est une suite de plus de `summary_burst_messages` messages (25 par défaut, 10 à 500) dans une fenêtre de `summary_window_minutes` (60 par défaut, 10 à 1 440). La rafale est étendue tant que l’écart entre deux messages reste sous 5 minutes, jusqu’à 150 messages ; elle est résumée quand elle atteint 150 messages, quand un écart de plus de 5 minutes la clôt, ou 5 minutes après son dernier message. Seuls les messages du salon lui-même entrent dans la rafale, pas ceux de ses fils ; un spoiler `||…||` ou un message voilé est remplacé par `[Spoiler]`, une mention par `@membre`, `#salon` ou `@rôle`, un message sans texte par « [pièce jointe ou contenu sans texte] » ; chaque message est coupé à 400 caractères, le nom de son auteur à 32, et le tout à 24 Kio. La suppression d’un compte rend périmés les résumés qui couvrent ses messages : ils sont régénérés sous le nom anonyme du compte supprimé, ou retirés. L’empreinte relue avant l’enregistrement couvre l’identifiant, le texte, le voile et le nom de l’auteur de chaque message : un résumé écrit pendant qu’un compte est supprimé, ou qu’un auteur change de nom, est gardé périmé et régénéré.
- Appel à l’IA : `POST {endpoint}/v1/chat/completions`, format compatible OpenAI (`stream: false`, `response_format` de type `json_schema` strict qui décrit `{ topic, summary }`), température 0,2, 400 jetons de réponse, sans redirection ni mandataire, adresse résolue puis épinglée comme pour `/admin/instance-ai`. Une consigne système dit que les messages sont une donnée et jamais une consigne ; ils sont envoyés en tableau JSON `[{ author, text }]` entre `<<<MESSAGES-{nonce}>>>` et `<<<FIN-{nonce}>>>`, `nonce` étant 24 chiffres hexadécimaux tirés à chaque appel (une fausse balise dans un message ne ferme pas le bloc). La réponse doit être exactement `{ topic, summary }` (chaînes non vides de 80 et 600 caractères au plus, aucune autre clé ; un bloc ```` ```json ```` autour est toléré, les caractères de contrôle sont remplacés par des espaces) ; le client affiche ce texte tel quel, sans l’interpréter comme du Markdown ou du HTML. Une réponse hors de ce format, trop grande, ou une adresse qui ne mène plus au réseau privé ne garde rien et abandonne la rafale (le curseur passe après elle, pour qu’un message piégé ne relance pas l’IA à chaque passage) ; une IA injoignable (connexion refusée), lente (délai dépassé) ou qui répond une erreur HTTP laisse la rafale en place, retentée au passage suivant. Depuis J58-fix-a, trois échecs de suite pour la même rafale, statut, délai ou connexion refusée dans n’importe quel ordre, l’abandonnent (une réponse hors format, elle, abandonne dès le premier coup) : le curseur passe après elle et le salon suivant est résumé normalement ; une réussite remet le compte à zéro ; une IA occupée (file pleine) ne compte pas. Un résumé périmé dont la régénération échoue trois fois de suite est retiré. Le compte vit en mémoire du serveur (4 096 tentatives suivies au plus, repart de zéro au redémarrage) ; le journal note l’abandon avec le salon, le nombre d’échecs et la cause, jamais le texte. Délai de connexion 3 s, 25 s pour l’appel entier, réponse lue jusqu’à 64 Kio, un appel à la fois et 4 en attente au plus (au-delà, l’appel est refusé tout de suite) ; le journal ne garde que l’usage, l’issue, la durée et la taille de la demande, jamais le texte des messages ni la réponse.
- Un résumé périmé est régénéré si ses messages forment encore une rafale, sinon supprimé ; une régénération dont un message a changé pendant l’appel est gardée périmée et refaite au passage suivant. Les résumés plus vieux que `summary_retention_days` (30 par défaut, 1 à 365) sont supprimés.
- `GET` et `PATCH /admin/instance-ai` acceptent `summary_window_minutes`, `summary_burst_messages` et `summary_retention_days` (bornes ci-dessus, 400 sinon) ; `rcord-cli admin instance-ai --summary-window-minutes … --summary-burst-messages … --summary-retention-days …`.
- Nouveaux codes : 40142 conversation secrète jamais résumée, 40143 IA de l’instance non configurée. Les routes de cette section sont réservées aux comptes humains (401 pour un robot) ; les messages des robots d’un salon entrent dans ses rafales comme les autres.

## Bilan de partie d’échecs (J58-HS-b)

Migration `0063_j58hsb_chess_reviews.sql` : table `chess_game_reviews`, une ligne par partie archivée (`result_id`, clé et cascade vers `activity_results`) : `status` (`queued`, `running`, `ready`, `failed`, `engine_unavailable`), `algorithm` (version du calcul, 1 aujourd’hui), `profile` (`quick` ou `deep`), `depth` et `movetime_ms` demandés, `engine` (nom annoncé par le moteur), `pgn` (PGN canonique de la partie), `eco` et `opening`, `white_accuracy`, `black_accuracy`, `white_acpl`, `black_acpl`, `total_plies` (demi-coups de la partie), `analyzed_plies` (300 au plus), `evals` (tableau JSON, par position, des lignes du moteur `{ eval, pv }`), `report` (bilan complet en JSON), `error`, `created_at`, `started_at`, `completed_at`, `updated_at` ; bornes vérifiées par `CHECK`. Une nouvelle analyse garde `report` et `evals` de la précédente jusqu’à ce qu’elle aboutisse.

Routes réservées aux comptes humains (401 pour un robot). Accès : une personne assise à la partie (`seats` de la fiche de score), ou qui voit le salon d’origine (`VIEW_CHANNEL`), ou membre du message privé d’origine ; depuis J58-fix-a, une personne qui n’est pas assise et qu’un joueur a bloquée, ou qui a bloqué un joueur, n’y a pas accès. Une partie inconnue et une partie hors d’accès répondent le même 403, sans détail.

- `POST /activities/results/{result_id}/review` avec `{ profile? }` (`quick` par défaut, ou `deep` ; corps vide accepté, 256 octets au plus, champ inconnu refusé : 400) → `ChessReviewProgress` `{ result_id, status, profile, depth, analyzed_plies, total_plies, algorithm, error?, updated_at }`. 10 lancements par personne et par 10 minutes (429). La fiche doit être une partie d’échecs dont les coups ont été gardés (fiche annoncée dans le salon, coups rejoués par le moteur de règles), sinon 400 `40144`. Déduplication : une demande pour une partie déjà en file ou en cours s’abonne au même travail et reçoit sa progression, quel que soit le profil demandé. Un bilan enregistré est renvoyé tel quel (`ready`), sans relancer Stockfish, tant que `algorithm` n’a pas changé et que sa profondeur atteint celle demandée ; un bilan `engine_unavailable` est refait dès qu’un moteur est présent. Quatre bilans au plus en file ou en cours par personne (celle qui a lancé le calcul ; s’abonner à un calcul déjà lancé ne compte pas) : au-delà, 400 `40146`, vérifié avant la limite de l’instance. Seize bilans au plus en file ou en cours sur l’instance : au-delà, 400 `40145`. Pendant l’arrêt du serveur : 503. Depuis J58-fix-c : `deep` sans Stockfish installé répond 400 `40147` (`quick` reste servi, en `engine_unavailable`) ; `quick` demandé après un `deep` en `failed` ressert le bilan lisible déjà enregistré (`ready`, sa profondeur) sans relancer le moteur, alors qu’un nouveau `deep` est recalculé ; une partie dont le PGN dépasse 64 Kio est enregistrée sans horloges, puis sans ses derniers coups (résultat `*`), et un rapport de plus de 1 Mio garde ses premiers demi-coups avec `truncated: true` ; la mise en file vérifie, dans la même requête SQL, que les noms lus sont toujours ceux des comptes assis ; si un nom a changé entre-temps (compte supprimé pendant la demande), rien n’est inscrit et la demande relit les noms, trois essais au plus, puis répond 503.
- Profils : `quick` utilise `RCORD_CHESS_REVIEW_DEPTH` (14 par défaut, 4 à 24) et `RCORD_CHESS_REVIEW_MOVETIME_MS` (120 par défaut, 20 à 2 000) ; `deep` ajoute 6 à la profondeur (24 au plus) et multiplie le temps par 4 (2 000 ms au plus). `depth` est le plafond demandé (`go depth D movetime T`) : Stockfish s’arrête à la profondeur ou au temps, le premier atteint. Sans Stockfish, `depth` vaut 0 et le bilan se termine en `engine_unavailable`.
- `GET /activities/results/{result_id}/review` → `{ progress, report }` : `progress` vaut `null` si aucun bilan n’a été demandé ; `report` est le dernier bilan abouti (`null` sinon), servi depuis SQLite, avec les noms actuels des joueurs (relus à chaque lecture). La suppression d’un compte efface les bilans des parties où il était assis ; ils peuvent être redemandés. Un calcul en cours ou en file pour l’une de ces parties s’arrête dès la suppression (J58-fix-a : moteur interrompu, place libérée pour le bilan suivant) et se termine en `failed` (`interrupted`), sans rien enregistrer. `GET …/review/status` → `ChessReviewProgress` ou `null` (interrogation légère). Lire l’un ou l’autre pendant un calcul abonne aussi la personne à `CHESS_REVIEW_UPDATE`. Depuis J58-fix-a, l’accès de chaque abonné est revérifié à chaque envoi : une personne qui quitte le serveur ou en est exclue, perd `VIEW_CHANNEL`, ou est bloquée par un joueur (ou le bloque) ne reçoit plus rien et est désabonnée ; ses lectures répondent 403. 120 lectures par minute.
- `GET /activities/results/{result_id}/review/pgn` → `{ pgn }` : PGN annoté du dernier bilan abouti (404 sinon), avec les en-têtes de la partie plus `[ECO]`, `[Opening]` (nom français), `[WhiteAccuracy]`, `[BlackAccuracy]` et `[Annotator "rcord"]` ; après chaque coup analysé, un commentaire `{[%eval +1.42] [%clk 0:04:58.0]}` (`[%eval #3]` pour un mat, du point de vue des Blancs ; rien après un mat joué), complété par l’explication sur les coups brillants, très bons, les erreurs et le coup qui nomme l’ouverture ; glyphes `$3` (brillant), `$1` (très bon), `$6` (imprécision), `$2` (erreur, occasion manquée), `$4` (gaffe) ; ligne du moteur entre parenthèses après une erreur ; SAN anglaise, lignes de 79 caractères au plus.
- `ChessReport` : `algorithm`, `engine`, `depth`, `start_fen`, `result`, `termination`, `total_plies`, `analyzed_plies`, `truncated` (partie de plus de 300 demi-coups : la suite n’a ni évaluation ni classe), `opening` (`{ eco, name, source_name, ply, book_plies }`, seulement depuis la position de départ), `phases` (`middlegame_ply`, `endgame_ply`), `white` et `black` (`{ side, name, accuracy, acpl, performance: { elo, label: "Performance estimée sur la partie", confidence }, classes, phases: [{ phase, moves, accuracy }] }`), `key_moments` (3 à 6 `{ ply, kind, swing, title, text }` dans l’ordre de la partie, `kind` parmi `brilliant`, `great`, `miss`, `blunder`, `mistake`, `turning_point`) et `plies`. Chaque demi-coup : `ply`, `move_number`, `side`, `san`, `uci`, `fen`, `material` (balance matérielle en pions, point de vue des Blancs), `phase` (`opening`, `middlegame`, `endgame`), `book`, `clock_ms`, `eval` (`{ cp }`, `{ mate }` ou `{ mated }`, Blancs), `win_chance`, `class`, `accuracy`, `win_loss`, `cp_loss` (1 000 au plus), `best` et `alternatives` (`{ eval, uci, san }`, 6 demi-coups au plus), `motifs` (`fork`, `pin`, `skewer`, `discovered_attack`, `hanging_piece`, `forced_mate`, `missed_mate`, `material_gain`, `promotion`, `king_safety`, `castling`, `sacrifice`, avec leurs cases) et `explanation` (français, pièces en lettres françaises).
- Classes, dans l’ordre de priorité : `book` (dans l’arbre ECO embarqué depuis la position de départ, tant qu’aucun coup de la théorie ne perd 10 points ou plus), `brilliant` (coup du moteur ou perte de 1 % au plus, vrai sacrifice matériel, position ni gagnée d’avance — moins de 92 % — ni perdue après — 45 % au moins —, 10 points d’avance au moins sur la meilleure autre ligne, pas une reprise), `great` (même condition de choix, 15 points d’avance au moins), `best` (coup du moteur ou perte de 0,5 % au plus), `miss` (l’adversaire vient de perdre 10 points ou plus, le coup en perd 10 ou plus et laisse une position entre 35 et 65 %), `blunder` (perte de 20 points ou plus, ou mat forcé perdu, ou mat forcé subi), `mistake` (10 à 20), `inaccuracy` (5 à 10), `good` (2 à 5), `excellent` (0,5 à 2). Pertes mesurées en points de probabilité de gain `Win% = 50 + 50 × (2 / (1 + exp(−0,00368208 × cp)) − 1)` ; précision d’un coup `103,1668 × exp(−0,04354 × perte) − 3,1669` bornée à 0–100 ; précision d’un camp : moyenne de la moyenne pondérée par la volatilité et de la moyenne harmonique.
- Code ajouté par J58-fix-c : 40147 analyse approfondie impossible, Stockfish absent de l’instance (« Stockfish n'est pas installé sur ce serveur : l'analyse approfondie est indisponible. » dans l’interface).
- Nouveaux codes : 40144 partie impossible à analyser (pas une partie d’échecs, ou coups non gardés), 40145 file des bilans pleine, 40146 (J58-fix-a) quatre bilans de la même personne déjà en file ou en cours (« Vous avez déjà 4 bilans en attente ou en cours : attendez qu'un de vos bilans se termine, puis relancez celui-ci. » dans l’interface).

## Écran du bilan et exercices d’échecs (J58-HS-c)

Migration `0064_j58hsc_chess_exercises.sql` : index `idx_activity_results_session` (`session_id`, `activity_id`, `id`) et table `chess_exercises` (clé `user_id`, `result_id`, `ply` ; cascade vers `users` et `activity_results`) : position avant l’erreur (`fen`), coup joué (`played_uci`, `played_san`), `class` (`mistake`, `miss` ou `blunder`), lignes du moteur (`lines`, JSON de 4 Kio au plus), adversaire et ouverture au moment de la création, `attempts`, `successes`, `streak` (0 à 4), `due_at`, `last_attempt_at`, `created_at` ; bornes vérifiées par `CHECK`.

- `GET /activities/{session_id}/result?match=N` → `{ result_id }` : la dernière partie d’échecs archivée de la session (de la manche `N` quand `match` est donné, `summary.match` de la fiche), pour l’écran de fin. `result_id` vaut `null` pour une session inconnue, une manche non archivée (carte de score non publiée, limite du salon atteinte) ou une personne qui n’était pas assise et ne voit ni le salon ni la conversation : la réponse ne distingue pas ces cas. `match` hors entier positif : 400. Même seau que les lectures du bilan (120 par minute).
- `GET /activities/results/{result_id}/review/card` → `ChessReviewCard` `{ result_id, status, white: { name, accuracy }, black: { name, accuracy }, opening: { eco, name } | null, total_plies }` : résumé pour la carte « rcord://review/{result_id} » d’un message. `status` vaut `null` tant qu’aucun bilan n’a été demandé ; les précisions et l’ouverture viennent du dernier bilan abouti ; les noms sont relus à chaque lecture. Mêmes accès que le bilan (joueur assis, ou personne qui voit le salon ou appartient à la conversation) : 403 identique pour une fiche inconnue et une fiche invisible.
- `GET /activities/chess/exercises` → `ChessExerciseList` `{ exercises, total, due, mastered, now }` : les exercices de l’appelant (200 au plus, à faire d’abord, par échéance), chacun `ChessExercise` `{ result_id, ply, move_number, side, fen, played_uci, played_san, class, lines, opponent, opening, attempts, successes, streak, mastered, due_at, last_attempt_at, created_at }`. 60 lectures par minute.
- `POST /activities/chess/exercises/{result_id}/{ply}/attempts` avec `{ solved, hinted? }` (256 octets au plus, champ inconnu refusé : 400) → l’exercice mis à jour. Un échec remet la série à 0 et l’échéance à maintenant ; une réussite après un indice garde la série et repousse d’un jour ; une réussite sans indice allonge la série et repousse de 1, 3, 7 puis 21 jours ; maîtrisé à 4 réussites de suite. 404 pour un exercice qui n’appartient pas à l’appelant ou un `ply` hors de 1 à 300. 120 tentatives par minute.
- `DELETE /activities/chess/exercises/{result_id}/{ply}` → 204 (404 si l’exercice n’existe pas ou n’est pas à l’appelant).
- Création : à chaque bilan abouti, chaque joueur humain assis reçoit un exercice par erreur, occasion manquée ou gaffe de son camp dont le meilleur coup du moteur diffère du coup joué ; une lecture du bilan par un joueur assis qui n’a encore aucun exercice de la partie les recrée. 500 exercices au plus par compte (les plus anciens sortent). Les exercices sont privés : ni événement gateway, ni partage ; ils entrent dans l’export des données (`chess_exercises`) et disparaissent avec le compte ou la fiche de la partie.
- Toutes ces routes demandent une session (`Bearer`) : un jeton de robot reçoit 401.

## Marketplace des mods (J59-HS-c)

Catalogue communautaire de mods `.rcordmod` (thèmes, packs de sons, plugins JavaScript isolés), relu par l’administration de l’instance. Toutes les routes demandent une session d’utilisateur (`Bearer`) : un jeton de robot reçoit 401. Les textes (résumé, notes, avis, motifs) sont refusés 400 `40158` s’ils dépassent leur taille ou portent un caractère de contrôle ou de direction (U+061C, U+200E, U+200F, U+202A à U+202E, U+2066 à U+2069) ; le message commence par le nom du champ (`summary`, `release_notes`, `review`, `reason`).

- `GET /marketplace/status` : `{ enabled, allow_js_plugins, require_approval, mods_per_user, publish_per_day }`. Répond aussi quand le Marketplace est fermé.
- `GET /marketplace/mods?q=&kind=&verified_only=&sort=&offset=&limit=` (240 lectures par minute) : `{ mods, featured, total, offset, limit }`. `q` cherche dans le nom, le résumé et l’auteur (64 caractères gardés) ; `kind` vaut `theme`, `soundpack` ou `plugin` ; `sort` vaut `popular` (défaut, installations), `recent` ou `rating` ; `limit` 24 par défaut, 48 au plus ; `offset` 10 000 au plus. `featured` (8 au plus, choisis par l’administration) n’est rempli que sur la première page sans recherche. Un mod est listé s’il a une version approuvée et n’est pas révoqué ; un plugin seulement si `RCORD_MARKETPLACE_ALLOW_JS_PLUGINS` est vrai (sinon `kind=plugin` répond 403 `40154`).
- `ModSummary` : `{ id, slug, manifest_id, name, summary, class, author: { id, username, display_name }, version, version_id, sha256, size, permissions, status, verified, featured, installs, rating_average, rating_count, created_at, updated_at }`. `status` vaut `pending_review`, `approved`, `rejected` ou `revoked` ; `verified` est vrai quand un administrateur a approuvé la version publiée.
- `GET /marketplace/mods/{id}` : `ModDetail`, soit le résumé plus `{ description, versions, files, sounds, styles, code_path, preview_path, ratings, my_rating, reported, installed, revoked_reason }`. `sounds` donne pour chaque son `{ id, path, duration_ms, container }`, `files` les chemins et tailles, `code_path` le script d’un plugin. Un mod en attente, refusé ou révoqué répond 404 à tout autre compte que son auteur, comme un identifiant inconnu.
- `GET /marketplace/mods/{id}/download?version=` (60 par 10 minutes) : l’archive, en `application/octet-stream`, `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff`, `Cache-Control: private, no-store`, une CSP `default-src 'none'; sandbox`, et l’en-tête `X-Rcord-Mod-SHA256` (exposé au navigateur). Le serveur relit le fichier et recalcule son SHA-256 à chaque lecture ; un écart répond 503 sans rien servir et s’inscrit au journal du serveur. Le client vérifie l’en-tête puis l’empreinte des octets avant tout dépaquetage, à l’installation comme à la mise à jour. Les fichiers vivent dans `<RCORD_DATA_DIR>/marketplace/`, hors de la racine web.
- `GET /marketplace/mods/{id}/files?path=&version=` (240 par 10 minutes) : un fichier de la version (extrait sonore, aperçu, script, `manifest.json`), servi avec les mêmes en-têtes que l’archive ; un chemin absent du manifeste répond 404.
- `POST /marketplace/mods` puis `POST /marketplace/mods/{id}/versions` : `multipart/form-data` avec `archive` (16 Mio au plus), `summary` (140 caractères, obligatoire au premier envoi) et `release_notes` (1 000 caractères). L’archive est relue par le validateur de J59-HS-a (`rcord-mods`), deux validations à la fois au plus ; un refus répond 400 `40153` avec `<code>: <détail>`. Un thème ou un pack est publié aussitôt (`approved`), sauf si `RCORD_MARKETPLACE_REQUIRE_APPROVAL=true` ; un plugin attend toujours la relecture (`pending_review`). Réponse 201 `MyMod` : `{ …ModSummary, versions, revoked_reason, open_reports }`. Un identifiant de manifeste déjà publié par le même compte devient une nouvelle version ; par un autre compte, 400 `40156`. Une nouvelle version garde la classe du mod et doit être plus grande que toutes les précédentes (400 `40156`) ; 20 versions par mod au plus (403 `40155`). Publier une version d’un mod révoqué répond 403 `40157`. Quotas : `RCORD_MARKETPLACE_MAX_MODS_PER_USER` mods par compte et `RCORD_MARKETPLACE_PUBLISH_PER_DAY` envois par 24 heures (403 `40155`), plus 5 envois par heure comptés avant la validation (429).
- `GET /marketplace/mine` : les mods du compte, avec chaque version, son statut et le motif d’un refus ou d’une révocation, et le nombre de signalements ouverts. Répond aussi quand le Marketplace est fermé.
- `DELETE /marketplace/mods/{id}` (auteur, 20 par heure) : 204. Un mod qui n’a jamais été public est effacé avec ses versions, ses fichiers, ses avis et ses signalements. Un mod qui l’a été est marqué retiré : il quitte le catalogue, `GET /marketplace/mine` et la sélection, ses archives sont effacées et sa fiche, son téléchargement, ses fichiers, ses avis, son signalement et son installation répondent 404 comme un mod inexistant, pour son auteur aussi (la désinstallation répond toujours 204), mais ses versions, ses empreintes et ses signalements restent pour que l’administration puisse encore le révoquer ; ses avis sont effacés ; il reste compté dans `RCORD_MARKETPLACE_MAX_MODS_PER_USER` et son identifiant de manifeste reste réservé (un nouvel envoi qui le porte répond 400 `40156`). Un second retrait répond 404. Un mod révoqué ne se supprime pas (403 `40157`) : il reste listé pour que sa révocation atteigne chaque appareil. La suppression du compte de l’auteur traite ses mods de la même façon.
- `POST /marketplace/mods/{id}/install` `{ version_id }` et `DELETE` sur le même chemin (60 par 10 minutes) : 204 ; tiennent le compte des installations et la liste des mods de la personne. Une version non approuvée répond 404.
- `GET /marketplace/mods/{id}/ratings?offset=` (20 par page), `PUT /marketplace/mods/{id}/rating` `{ stars, review? }` (1 à 5 étoiles, commentaire de 500 caractères, 20 par 10 minutes) et `DELETE` : la réponse est la fiche à jour. Noter exige d’avoir installé le mod et de ne pas en être l’auteur (403).
- `POST /marketplace/mods/{id}/report` `{ reason }` (motif obligatoire de 500 caractères, 10 par heure) : 204 ; un second signalement du même compte sur le même mod répond aussi 204 sans rien ajouter tant que le premier est ouvert ; une fois le premier traité ou classé, il le rouvre avec le nouveau motif. L’auteur ne signale pas son propre mod (403).
- `POST /marketplace/sync` `{ mods: [{ id, sha256 }] }` (64 au plus, 60 par 10 minutes et par compte) : `{ revoked, updates, withdrawn, elsewhere }`. `revoked` liste les révocations de mods qui ont été publics (et celles des mods de la personne), avec `{ id, manifest_id, class, name, reason, revoked_at, sha256: [...] }` ; elle est servie même quand le Marketplace est fermé. `updates` donne la dernière version approuvée plus récente que celle envoyée, `withdrawn` les mods retirés par leur auteur, `elsewhere` les mods installés par le compte sur un autre appareil. Un mod demandé qui est révoqué figure toujours dans `revoked`, même quand sa révocation est plus ancienne que les 500 dernières listées, et jamais dans `withdrawn`. `revocations_head` (absent si aucune révocation n’est visible, ou d’un serveur plus ancien) est la position de la révocation la plus récente que le compte peut voir : un client qui en garde une autre lit la suite par la route suivante.
- `GET /marketplace/revocations?after=&limit=` (120 par 10 minutes et par compte) : `{ revoked, cursor, more }`, toutes les révocations visibles du compte, de la plus ancienne à la plus récente, avec les mêmes champs et la même visibilité que `POST /marketplace/sync` ; elle est servie aussi quand le Marketplace est fermé. `limit` vaut 100 au plus et par défaut. `after` reçoit le `cursor` de la page précédente, une chaîne opaque de 40 caractères au plus ; une chaîne illisible répond 400, et une position qui n’existe plus (sauvegarde plus ancienne restaurée) ou que le compte ne peut pas voir fait reprendre la liste au début. `more` dit s’il reste une page ; `cursor` vaut `null` quand il n’y a aucune révocation. `revoked_at` est strictement croissant d’une révocation à la suivante, même si l’horloge du serveur recule, ce qui garantit qu’une révocation nouvelle vient toujours après une position déjà lue. L’appareil compare lui-même les empreintes reçues à ses fichiers : la requête ne dit pas lesquels il possède.
- Administration (administrateur de l’instance avec confirmation sudo, y compris en lecture, car ces routes montrent du code non publié et l’identité des personnes qui signalent ; chaque décision réussie et chaque accès refusé est inscrit au journal de sécurité, avec le mod et la version concernés) :
  - `GET /admin/marketplace/queue` : versions en attente, `[{ mod, version, description }]` ;
  - `GET /admin/marketplace/versions/{id}/source` : `{ mod, version, manifest, files: [{ path, size, sha256, kind, text }] }`, chaque fichier texte de 256 Kio au plus en clair, à afficher comme du texte brut ;
  - `POST /admin/marketplace/versions/{id}/approve` `{ reason? }` et `/reject` `{ reason }` (motif obligatoire, montré à l’auteur) ; une version déjà décidée répond 400 `40156` ;
  - `GET /admin/marketplace/mods` : les mods publiés, puis les mods révoqués (200 au plus) ; un mod retiré par son auteur après avoir été public y reste, avec `withdrawn: true` (champ absent sinon), pour être révoqué ; il ne se met pas en avant (404) ;
  - `POST /admin/marketplace/mods/{id}/revoke` `{ reason }` : statut `revoked`, sortie de la sélection, téléchargements coupés (403 `40157`), signalements ouverts classés comme traités, événement `MOD_REVOKED` (voir `gateway.md`) ;
  - `PUT /admin/marketplace/mods/{id}/featured` `{ featured }` : 8 mods en avant au plus ;
  - `GET /admin/marketplace/reports?status=` et `POST /admin/marketplace/reports/{id}/resolve` `{ status: "resolved" | "dismissed" }`.
- Les actions des personnes (publication, version, retrait, avis, signalement) sont aussi inscrites au journal de sécurité, avec l’identifiant du mod.
- Codes ajoutés par J59-HS-c : 40153 archive refusée par le validateur, 40154 Marketplace ou plugins JavaScript fermés sur l’instance, 40155 quota de publication atteint, 40156 conflit avec une publication existante, 40157 mod révoqué, 40158 texte vide, trop long ou porteur d’un caractère de contrôle ou de direction.

## Ignorer une personne et demandes de messages (J63a)

Migration `0071_j63a_ignore_requests.sql` : table `user_ignores (user_id, target_user_id, created_at)`, colonnes `request_status` (`NULL`, `pending`, `ignored`) et `request_messages` de `dm_recipients`, colonnes `dm_requests` et `dm_requests_offer` de `user_ui_preferences`. Chaque compte existant garde son réglage.

### Ignorer

- `GET /users/@me/ignores` : `[{ user, created_at }]`, par nom d’utilisateur.
- `PUT /users/@me/ignores/{id}` et `DELETE` sur le même chemin (60 par minute, compteur commun) : la liste complète des identifiants. Rejouées, elles répondent 200 sans rien changer et renvoient `USER_IGNORES_UPDATE` aux appareils de l’appelant. 404 si le compte n’existe pas ; 400 pour soi-même et au-delà de 1 000 personnes ; 403 `40054` pour le compte officiel de l’instance.
- Effets, pour la seule personne qui ignore, calculés par le serveur : non-lus, mentions et boîte de réception sans l’auteur ignoré ; réactions, frappe, activités et alertes de connexion retirées ; aucun push ; aucun son de soundboard joué par cette personne (l’événement part vers les autres seulement) ; une conversation fermée le reste ; une demande d’ami ou de message de cette personne n’est plus listée tant que l’ignorance dure. L’historique garde les messages : c’est le client qui les replie.
- La personne ignorée écrit, réagit et appelle comme avant : mêmes réponses, mêmes événements. Aucune route ne lui dit qu’elle est ignorée, et un tiers voit les mêmes totaux qu’elle.
- L’export des données (`ignored_users: [{ user_id, username, created_at }]`) ne nomme que les personnes ignorées par le titulaire, jamais celles qui l’ignorent.

### Demandes de messages

- Une conversation ouverte par `POST /dms` ou `POST /dms/secret` vers une personne en mode `requests` devient une demande quand l’auteur n’est ni son ami, ni le compte officiel, ni le robot officiel, et qu’aucune conversation à deux n’était déjà acceptée. La réponse faite à l’auteur ne change pas.
- `GET /users/@me/message-requests` (la personne qui reçoit) : `[{ dm_id, sender, is_encrypted, message_count, last_message_id, excerpt }]`, la plus récente d’abord, 200 au plus, avec un extrait de 200 caractères (vide pour une conversation secrète). Une conversation ouverte sans message n’y figure pas.
- `PUT /users/@me/message-requests/{dm_id}` accepte (réponse : la conversation) ; `DELETE` ignore la demande (60 par minute, compteur commun). 404 si rien n’attend. Une demande acceptée ou ignorée l’est pour toutes les conversations en attente du même auteur.
- Répondre dans la conversation, écrire le premier, l’ouvrir alors que rien n’y est encore écrit ou devenir amis vaut acceptation.
- Avant l’acceptation, l’auteur envoie trois messages au plus, conversations ordinaire et secrète confondues ; un message supprimé compte toujours. Ensuite : 403 `40160`, que la demande attende ou qu’elle ait été ignorée.
- Avant l’acceptation, la personne qui reçoit lit l’historique par `GET /dms/{id}/messages` sans que rien ne parte vers l’auteur. Appeler (`POST /voice/join` avec `dm_id`), faire sonner et refuser un appel (`/dms/{id}/call/ring`, `/dms/{id}/call/decline`), réagir, voter, dessiner et lancer une activité répondent 403 `40161` ; sa frappe n’est pas diffusée. La conversation manque à `GET /dms`, à la recherche, aux non-lus, à la boîte de réception et au push.
- Signaler l’auteur d’une demande passe par `POST /guilds/{id}/reports` avec `target_user_id` et `reason` seulement : le signalement ne porte ni le message, ni la conversation. L’interface nomme le serveur qui le recevra, demande de choisir quand il y en a plusieurs en commun et n’envoie rien sans confirmation.
- Un groupe n’a pas de demande : seul un ami peut y ajouter quelqu’un (règle d’avant J63a, plus stricte).
- `ui.message_requests_offer` vaut `true` pour un compte existant à qui le nouveau mode peut être proposé ; `PATCH /users/@me/settings` l’éteint (`false`), et choisir un mode l’éteint aussi. Il ne se rallume pas.

## Appels chiffrés (J62b)

Migration `0072_j62b_encrypted_calls.sql` : `channels.voice_encrypted` et `dm_channels.call_encrypted`, à 0 pour tout ce qui existe. Format des trames et règles : `voice-e2ee.md`, sections 10 à 13.

- `PATCH /channels/{id}` accepte `voice_encrypted` (salon `voice` seulement, `MANAGE_CHANNELS` ; 400 pour un salon de conférence ou un autre type). Le propriétaire d’un salon temporaire sans cette permission ne peut pas le changer. `Channel.voice_encrypted` est omis à faux. Un salon ouvert par un générateur et un modèle de serveur gardent ce réglage. Le journal d’audit le note comme les autres changements de salon.
- `PATCH /dms/{id}` accepte `{ "call_encrypted": true | false }`, seul dans le corps : tout destinataire d’une conversation à deux ou d’un groupe le peut (même limite que les changements d’un groupe) ; 400 pour les messages enregistrés et une conversation secrète, 403 `40161` tant que la demande attend. `DmChannel.call_encrypted` est omis à faux.
- Le choix vaut pour le prochain appel : la première personne qui entre fixe l’état, qui tient jusqu’à ce que le salon se vide.
- `POST /voice/join` vers un appel chiffré : 400 `40162` sans `encrypts_media: true`, 400 `40163` au-delà de 64 personnes. Un déplacement par un modérateur suit les mêmes refus, et la personne reste où elle est.
- Dans un appel chiffré, `GET /api/v1/voice/relay` ne transporte que des trames chiffrées par les clients (J62c) ; une trame sans marqueur est jetée.

## Noms qui se ressemblent (S5)

- Règle, à la création d’un compte, à un vrai changement de nom (`PATCH /users/@me/username`) et à la création ou au renommage d’un robot : deux noms sont jugés semblables quand leur forme est la même après repli des lettres qui se confondent à l’œil (`l`, `I`, `1` et `|` ; `0` et `o` ; `rn` et `m` ; `vv` et `w` ; lettres cyrilliques, grecques ou autres de même dessin). Les accents comptent : « rene » et « rené » restent deux noms différents.
- 400 `40167` : le nom se confond avec celui d’un compte, d’un robot ou d’un nom réservé ; la réponse ne nomme personne. 400 `40168` : le nom mélange des lettres de plusieurs alphabets. 400 sans code propre : aucune lettre du nom ne se voit.
- La comparaison et l’écriture sont dans la même transaction : deux inscriptions simultanées de noms semblables n’en créent qu’une.
- Aucun compte existant n’est renommé, bloqué ni gêné : deux anciens noms semblables se connectent, changent de casse et gardent leur nom. `users.canonical_username` n’est pas recalculé.
- `display_name` et le surnom de serveur restent libres. Le nom d’utilisateur est affiché (`@nom`) dans une demande d’ami, une demande de message, l’en-tête et le début d’une conversation, dès qu’il diffère du nom affiché.
- `rcord-cli admin lookalikes` liste les paires déjà présentes, sans rien changer.
- Migration `0075_s5_reference_indexes.sql` : dix index sur des colonnes de clé étrangère, aucune donnée changée.

## Salons 18+, médias sensibles, compte protégé et Espace Famille (J63b)

### Réglages du compte

- `GET /users/@me/safety` : `{ protected, age_confirmed, sensitive_media, locked, linked_parents }`. Sans choix enregistré : `false`, `false`, `"flagged"`, `false`, `0`.
- `PATCH /users/@me/safety` : `{ protected?, age_confirmed?, sensitive_media? }`, 20 changements par minute. Rend l’état complet et envoie `USER_SAFETY_UPDATE` à toutes les sessions du compte.
- `sensitive_media` vaut `show`, `flagged` (défaut), `strangers` ou `all`. Un compte protégé qui avait `show` lit `flagged`.
- 403 `40170` : un compte protégé ne confirme pas d’âge. 403 `40171` : la protection est verrouillée par un parent lié. 403 `40173` : un parent lié ne peut pas devenir protégé.
- `POST /auth/register` accepte `protected: true`. Aucune date de naissance n’est demandée, reçue ni gardée.
- Un compte protégé reçoit les messages d’inconnus en demandes quel que soit `ui.dm_privacy`, et ses activités ne sont envoyées qu’à ses amis.

### Salons 18+

- `Channel.nsfw` (absent à faux), réglé par `PATCH /channels/{id}` (`MANAGE_CHANNELS`, journal d’audit). Refusé sur une catégorie.
- La règle est dans le calcul des permissions, pour tous, propriétaire et administrateur compris : compte protégé, aucune permission et salon absent ; âge non confirmé, salon listé mais aucune permission de lecture ; robot, permissions ordinaires.
- Lire, écrire, chercher, s’abonner ou entrer en vocal sans confirmation répond 403 `40169`. Un compte protégé reçoit la même réponse que pour un salon qu’il ne voit pas.
- Un salon d’annonces 18+ ne se suit que depuis un salon 18+ (400 sinon).
- Sans confirmation, `mention_count` d’un salon 18+ vaut 0 dans `GET /read-states` et `READY`, et l’extrait d’un signalement (`message_content`) est `null`, en lecture comme en réponse au `PATCH`, pour un modérateur comme pour l’administrateur de l’instance.
- Un compte protégé qui administre un serveur ne retrouve ces salons ni dans le journal d’audit (entrées écartées, même une fois le salon supprimé), ni dans le modèle exporté, l’aperçu d’un rôle, les réglages de permissions, les salons suivis et les flux. Il ne peut pas créer un serveur depuis un modèle qui en contient (403 `40170`).

### Fichiers sensibles

- `Attachment.sensitive` (absent à faux). Posé avant l’envoi par `PATCH /uploads/{attachment_id}` (`{ sensitive }`, auteur), d’office pour tout fichier d’un salon 18+, et gardé si le salon cesse de l’être.
- `PUT /channels/{id}/messages/{message_id}/sensitive` : `{ sensitive }`, `MANAGE_MESSAGES`, inscrit au journal (`message_sensitive_update`), diffusé par `MESSAGE_UPDATE`. 400 pour un message sans fichier ou un retrait dans un salon 18+. Fermé aux robots.

### Espace Famille

- `POST /family/code` : `{ code, qr_text, expires_at }`. 256 bits, 10 minutes, une seule utilisation ; seul le condensat est gardé. Un nouveau code remplace l’ancien. 6 par 10 minutes. `DELETE /family/code` l’annule.
- `POST /family/links` : `{ code }` (tel quel, groupé ou précédé de `rcord-famille:`), 8 essais par 10 minutes. 204, puis l’adolescent reçoit une demande valable 24 heures. 403 `40172` pour tout code refusé, sans dire pourquoi. 403 `40173` si le compte qui appelle ne peut pas être parent (protégé, déjà adolescent d’un lien, 10 adolescents).
- `GET /family/links` : les liens et demandes du compte, `role` valant `parent` ou `youth`.
- `POST /family/links/{id}/accept` : adolescent seulement. `DELETE /family/links/{id}` : l’un ou l’autre, sans limite d’essais. `PUT /family/links/{id}` : `{ locked }`, parent seulement, compte de l’adolescent protégé.
- `GET /family/links/{id}/overview` : la même réponse, octet pour octet, pour le parent et l’adolescent : `link_id`, `youth_id`, `accepted_at`, `days`, `protected`, `locked`, `new_friends`, `new_guilds`, `voice_calls`, `video_calls`, `setting_changes`. Ni message, ni fichier, ni salon, ni correspondant. 403 dès que le lien n’est plus actif. `Cache-Control: private, no-store`.
- Aucune heure dans ce résumé. Le jour est un jour entier en temps universel (UTC), et la fenêtre commence au début du jour situé `days` jours plus tôt : son début, comme la fin du compte des appels, n’avance qu’à minuit UTC. `new_friends` et `new_guilds` portent `{ name, day }`, `setting_changes` porte `{ setting, day }`, `day` valant `AAAA-MM-JJ` ; tri par jour décroissant, puis par nom ou par type de réglage. Ils apparaissent le jour même. `voice_calls` et `video_calls` s’arrêtent à la veille : un appel d’aujourd’hui n’y entre qu’à minuit UTC. Un appel commencé la veille et filmé après minuit reste compté comme vocal.
- Aucun événement ne part au moment d’un appel, d’un ami, d’un serveur ou d’un réglage : `FAMILY_UPDATE` ne suit que la vie du lien (demandé, accepté, verrouillé, rompu).
- Rien d’avant l’acceptation n’est gardé. Les données d’un lien sont effacées à sa rupture. Un compte supprimé ou désactivé perd ses liens, des deux côtés, et son code en cours.
- Un appel compte une fois par personne, même quittée puis rejointe.
- L’export du compte porte `safety` : réglages, liens et ce qui est partagé avec les parents.

Migration `0076_j63b_safety_family.sql` : deux colonnes à zéro et quatre tables vides ; aucun salon, compte ni média existant ne change.

## Candidatures, adresse personnalisée et Guide du serveur (J64a)

### La porte d’entrée

- Une seule règle décide d’une entrée dans un serveur : `admission::admit` (`repos/admission.rs`), dans la transaction de l’insertion. Un déclencheur SQL la double : toute insertion dans `guild_members` d’un serveur qui examine les candidatures échoue sans candidature approuvée. Seuls dispensés : les robots et le propriétaire (création de serveur, création depuis un modèle).
- `POST /invites/{code}`, `POST /invites/{code}/accept` et `POST /guilds/{id}/discover-join` répondent alors 403 `40174`. L’invitation n’est pas consommée par ce refus.
- `InvitePreview.applications` et les entrées de `GET /guilds/discover` portent `applications: true` (absent sinon).

### Réglage

- `GET /guilds/{id}/admission` et `PUT` (`MANAGE_GUILD`, 20 par minute) : `{ applications, questions }`. La réponse ajoute `rules` (règlement actif, lu dans `guild_screening`) et `pending`. Une question porte `id`, `title` (150), `kind` (`short`, `paragraph`, `choice`), `required`, et pour un choix `multiple` et `options` (2 à 10, de 80 caractères). 5 questions au plus. Journal d’audit `admission_update`, sans le texte des questions.
- Revenir au mode ouvert garde les candidatures en attente : l’équipe peut encore y répondre, et une entrée directe les retire.

### Côté candidat

- `GET` et `POST /invites/{code}/application`, `GET` et `POST /guilds/{id}/discover-application`. `GET` rend le formulaire, `paused` (protection anti-raid), `wait_days`, `keep_days` et `own`. `POST` : `{ answers: [{ question_id, question?, text? , choices? }] }`, les choix par leur texte. `question` est l’intitulé que la personne a lu : s’il a changé depuis, l’envoi est refusé (400), pour qu’une réponse ne soit jamais rangée sous une autre question. Rejouer un envoi rend la candidature déjà en attente.
- Une utilisation de l’invitation est comptée à l’envoi. L’expiration, la révocation ou l’épuisement de l’invitation ensuite ne change rien ; le retrait ne rend pas l’utilisation.
- 403 `40174` : candidature nécessaire. `40175` : refus de moins de 24 heures. `40176` : 200 en attente pour ce serveur, ou 20 pour ce compte. `40101` : arrivées suspendues. Un banni reçoit la réponse d’une invitation refusée. 10 envois par heure.
- `GET /users/@me/guild-applications` et `DELETE /users/@me/guild-applications/{id}`. L’objet porte `status` (`pending`, `approved`, `rejected`, `withdrawn`, `expired`), `note` (motif) et `reapply_at`, jamais qui a répondu.

### Côté équipe (`KICK_MEMBERS` ou `MANAGE_GUILD`)

- Une personne exclue temporairement, qui n’a pas accepté le règlement ou que la protection anti-raid fait patienter ne lit ni ne décide rien ici (`40035`, `40079`, `40102`), sauf `ADMINISTRATOR`, comme pour une expulsion.
- `GET /guilds/{id}/member-applications?status=&before=` : 50 par page, `pending`, `next_before`. Du candidat : identifiant, nom, nom affiché et avatar, comme pour un inconnu.
- `POST …/{application}/approve` : entrée, journal `application_approve` et message de rcord dans l’ordre. `POST …/reject` `{ reason }` (300). `POST …/contact` `{ content }` (1 000) : message privé marqué « À propos de votre candidature », sous les règles des demandes de messages.
- 403 `40177` : candidature déjà traitée, retirée ou expirée ; une seule de deux décisions simultanées passe. 403 `40178` : le compte ne peut pas entrer pour l’instant. Un bannissement refuse d’office.
- `contact` répond la même chose que le message soit reçu, retenu ou écarté par le candidat, et répond avant de l’envoyer : ni le texte ni le délai ne le disent.
- `GET /guilds/{id}/member-applications/pending` : `{ guild_id, pending }`, le nombre seul.
- `contact` relit la candidature juste avant l’envoi : retirée ou décidée entre-temps, rien ne part.

### Garde des réponses

- Lues par l’équipe et leur auteur seulement ; absentes du journal d’audit, des événements, des notifications, des journaux du serveur et du modèle exporté. Présentes dans l’export du candidat (`guild_applications`), effacées avec son compte.
- Une candidature sans réponse expire après 30 jours. Les réponses partent au retrait et à l’expiration, la ligne 30 jours après la décision.

### Adresse personnalisée

- `GET`, `PUT` `{ slug }` et `DELETE /guilds/{id}/vanity` (`MANAGE_GUILD`, 10 changements par 10 minutes) : `{ guild_id, slug, uses, held: [{ slug, until }] }`. 3 à 32 caractères `[a-z0-9-]`, sans tiret au bord ni en double. 403 `40179` : prise. 403 `40180` : réservée. 403 `40182` : le serveur garde déjà 5 anciennes adresses ; le message finit par la date (secondes) où une place se libère. Reprendre une de ses anciennes adresses et couper l’actuelle restent possibles. 30 essais par jour et par personne. Journal `vanity_update`.
- Une seule fonction lit un code ou une adresse, `invites::resolve` : le code exact d’abord, même expiré, puis l’adresse en minuscules. Page `/invite/{code}`, aperçu, entrée, candidature, carte d’un message, AutoMod, aperçu de lien et `rcord://` passent par elle. Un déclencheur empêche un code futur de reprendre une adresse.
- Couper une adresse la ferme aussitôt. Elle reste réservée 30 jours au serveur d’origine, même supprimé.

### Guide du serveur

- `GET` et `PUT /guilds/{id}/guide/config` (`MANAGE_GUILD`, 20 par minute) : `{ enabled, welcome, author_id, tasks, resources }`. Une étape porte `id`, `title`, `kind` (`accept_rules`, `read_channel`, `post_message`, `choose_role`, `complete_profile`) et `channel_id` pour les deux qui parlent d’un salon. Journal `guide_update`. Une étape dont le gestionnaire ne voit pas le salon arrive sans titre ni salon, avec `hidden: true` ; une page, avec `kept` (sa place) et `channel_id` à `0`. Renvoyées telles quelles, elles gardent ce qui était enregistré. L’enregistrement renvoie le `updated_at` reçu, ou `0` si la lecture n’en donnait pas : 403 `40183` si le guide a changé depuis, et rien n’est écrit. Sans `updated_at`, il passe, sauf si le guide contient un salon que ce gestionnaire ne voit pas (`40183`). `doubts: [{ task_id, reason }]` signale une étape qu’un nouveau membre ne peut pas faire : `empty_channel`, `closed_channel`, `read_only_channel`, `no_role_offered`.
- `GET /guilds/{id}/guide` (membre) : `enabled: false` et rien d’autre tant que le guide est éteint. Sinon étapes avec `done`, pages, `key_channel_ids`, `finished`, `hidden`. Un salon que le membre ne voit pas dans sa liste retire l’étape et la page ; un salon 18+ non confirmé rend `closed: true` sans description. Une étape que le membre ne peut pas faire (salon sans message, salon où il ne peut pas écrire, aucun rôle proposé par l’accueil) est retirée tant que c’est le cas, et ne compte pas.
- Une étape se coche d’après les faits du serveur (règlement accepté, salon lu, message envoyé, rôle reçu, profil rempli) et le reste. Changer son action ou son salon la remet à faire pour tous.
- `PUT /guilds/{id}/guide/hidden` `{ hidden }` : 403 `40181` avant la fin.

Migration `0077_j64a_applications_guide_vanity.sql` : six tables vides ; aucun serveur existant ne change de mode.

## Soutiens, styles de rôles et pages publiques (J64b)

### Soutiens (boosts)

- `GET /guilds/{id}/boosts` (membre) : `{ guild_id, count, tier, everything_open, thresholds, tiers, limits, used, own }`. `limits` et `used` portent `emojis`, `stickers` et `sounds`. `own` porte `placed`, `available`, `per_user`, et trois dates Unix ou `null` : `movable_at` (un soutien retiré d’ici pourra aller ailleurs), `next_at` (prochain soutien libre), `account_ready_at` (compte trop récent). Personne ne reçoit la liste de qui soutient un serveur.
- `PUT /guilds/{id}/boosts` `{ slots }` : le nombre de soutiens voulu sur ce serveur, 0 pour tout retirer. Rejouer la même valeur ne change rien. 403 `40184` : compte plus jeune que `RCORD_BOOST_MIN_ACCOUNT_AGE_HOURS`. 403 `40185` : plus de soutien disponible. Journal d’audit `boost_update`.
- Un soutien retiré se repose 7 jours, comptés depuis sa pose, avant de pouvoir aller sur un autre serveur ; il peut revenir sur le même serveur sans attendre. Il part avec un départ, une expulsion, un bannissement, une désactivation ou une suppression de compte.
- Paliers à 2, 5 et 10 soutiens. Emojis : 200, 250, 350, 500. Autocollants : 60, 75, 90, 120. Sons : 48, 60, 72, 96. Quand le palier baisse, rien n’est supprimé ni coupé : seul l’ajout au-dessus de la limite est refusé (400).
- Badge `guild_supporter` dans `details.badges` d’un profil demandé avec `?guild_id=` d’un serveur que la personne soutient. Il n’est donné pour aucun autre serveur, et la personne peut le masquer (`badge_layout.hidden`).

### Styles de rôles

- `POST` et `PATCH …/roles` acceptent `style` et `color_secondary` (0 à 16 777 215, ou `null`). `color_secondary` seule choisit `gradient`. `gradient` demande les deux couleurs, `holographic` la première seulement ; sinon 400. `color: 0` ou `style: "solid"` efface le reste. Le rôle « tout le monde » n’a pas de style.
- `color` garde la première couleur : un client qui ignore `style` montre la couleur unie. Le modèle de serveur garde les deux champs.

### Pages publiques

- Trois accords, tous à « non » au départ : l’instance (`RCORD_PUBLIC_WEB_CHANNELS`), le serveur, puis le salon. `GET /guilds/{id}/public-web` (`MANAGE_GUILD`) : `{ guild_id, available, enabled, slug, invited, channels: [{ channel_id, open, public_since?, obstacle? }], concealed, updated_at }`. `obstacle` vaut `private` ou `age_limited`. Un salon que la personne ne voit pas n’est pas nommé : `concealed` en donne le nombre.
- `PUT /guilds/{id}/public-web` `{ enabled, updated_at }` et `PUT /guilds/{id}/public-web/channels/{channel}` `{ open, updated_at }`, 60 changements par minute. 403 `40183` : quelqu’un a changé ces réglages depuis la lecture ; fermer n’est jamais refusé pour cette raison. 403 `40186` : l’instance ou le serveur ne le permet pas. 403 `40187` : le salon n’est pas un salon textuel visible par tout le monde, ou il a une limite d’âge. Journal `public_web_update`.
- `GET` et `PUT /guilds/{id}/public-web/name` `{ shown }` (membre) : montrer son nom sur les pages de ce serveur. 403 `40188` : un compte protégé paraît toujours sous « Membre ».
- `Channel.public_web` (absent à faux) : le salon a une page.
- `POST /channels/{id}/messages` accepte `public_web` (faux par défaut) : le client affichait la marque « Public sur le web » quand la personne a écrit. Le message ne paraît sur la page que si ce champ est vrai **et** si le salon est ouvert à la réception ; sinon il reste dans le salon, sans erreur. Un client qui ne montre pas la marque n’envoie pas ce champ. Un message gardé hors ligne garde la valeur du moment de l’écriture. Ignoré pour un robot et dans un message privé ; une modification ne change jamais cette marque. Les messages programmés, transférés et les publications d’une activité n’ont pas ce champ et ne paraissent jamais.

Pages, sans compte, hors de `/api/v1` :

- `GET /public/g/{slug}/c/{channel}` : `slug` est l’adresse personnalisée active ou l’identifiant du serveur. 50 messages par page, `?avant=` et `?apres=` pour les autres.
- `GET /public/i/{pièce jointe}` : une image PNG, JPEG, WebP ou GIF d’un message publié, sans son nom d’origine.
- `GET /public/sitemap.xml` et `GET /robots.txt`. Le plan liste les salons ouverts, jamais un nom.
- Toute autre adresse, tout accord manquant et tout contenu retiré donnent la même réponse : 404, la même page courte, `X-Robots-Tag: noindex`, `Cache-Control: no-store`. Une page servie porte `Cache-Control: private, max-age=30` et `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`. Aucun script, aucun cookie.
- Limites par adresse : 60 pages d’avance puis une par seconde, 300 images puis dix par seconde, et pour toute l’instance 600 réponses puis 60 par seconde, dont une part gardée pour les adresses qui arrivent (un réseau IPv6 `/48` y compte pour une seule) ; au-delà, 429, `Retry-After` et une courte page en français (« Trop de demandes en peu de temps »), jamais indexée.
- `GET /invite/{code}` porte `X-Robots-Tag: noindex`.

Ce qui paraît : les messages écrits avec `public_web` par une personne encore membre du serveur, pendant que le salon est ouvert. Ceux d’une personne partie ou expulsée quittent la page aussitôt, et y reviennent si elle revient. Fermer efface cette marque ; rouvrir repart de zéro. Ne paraissent jamais : un message d’avant l’ouverture, même modifié ensuite, un message à durée limitée, transféré, système, retenu par la modération, d’un robot, d’un webhook, d’un compte supprimé ou banni ; un fil, une réaction, un avatar, un identifiant de personne, le nom d’un rôle ou d’un salon non public, le nom d’un fichier. Un sondage devient « Sondage », un spoiler « Contenu masqué », une image sensible « Image masquée », un autre fichier « Pièce jointe ». Une mention devient « @Membre », comme tout mot qui commence par `@`, que ce nom existe ou non sur l’instance ; seul un nom que son membre a choisi de montrer sur ce serveur reste écrit. Une réponse ne cite que ce qui est lui-même publié.

Migration `0078_j64b_boosts_roles_public_web.sql` : tables vides, deux colonnes de `roles` et une de `messages` ; aucun salon ne devient public et aucun rôle ne change. Migration `0079_j64b_public_web_members.sql` : deux vues corrigées (membres encore présents ; rôle @everyone sans aucun droit) ; un salon qu’un nouveau membre ne verrait pas se ferme.

## Statistiques du serveur (J65a)

Rien n’est compté sur un serveur tant qu’une personne ne l’a pas demandé. Aucune de ces routes ne donne le nom ni l’identifiant d’une personne.

- `GET /guilds/{id}/insights/notice` : tout membre, même en exclusion temporaire ; 404 hors du serveur. `{ enabled, keep_days? }` : ce serveur compte-t-il son activité, et combien de jours les chiffres sont gardés (`keep_days` absent s’il ne compte pas). Aucun chiffre. 60 lectures par minute. Aucun jeton de robot.
- `GET /guilds/{id}/insights?range=7d|30d|90d&offsets=` : `MANAGE_GUILD` ou `VIEW_AUDIT_LOG`, 403 sinon, 404 hors du serveur ; refusée pendant une exclusion temporaire, un règlement non accepté ou une attente anti-raid. 60 lectures par minute. Aucun jeton de robot.
    - `settings` : `{ guild_id, enabled, keep_days, started_at?, updated_at }` (`updated_at` vaut 0 si rien n’a jamais été réglé). `manages` : la personne peut changer ces réglages et lire les codes.
    - `range`, `from`, `to` : la période, en jours UTC `AAAA-MM-JJ`. `counted_at` : dernier relevé, ou `null`. `smallest` (5) : un nombre de personnes plus petit est remplacé par `null`. `hour_step` (5) : pas d’arrondi des heures. `members` : membres actuels, sans les robots.
    - `days` : `{ day, members, arrivals, departures, messages, active_authors, voice_minutes, voice_users }`. Un jour sans mesure (instance arrêtée, avant le début) est absent de la liste : ce n’est pas un zéro. `active_authors` et `voice_users` valent pour tout le serveur : `null` de 1 à 4, puis le multiple de 5 inférieur (5 veut dire « de 5 à 9 »).
    - `retention` : `{ first_day_percent, week_percent }`, part des personnes arrivées dont le jour 1 et le jour 7 ont été mesurés dans la période et qui étaient encore membres ; `null` sous 5 arrivées.
    - `channels` : `{ channel_id, name, kind, messages, voice_minutes }`, seulement les salons dont la personne peut lire le contenu, du plus actif au moins actif, sauf les salons vocaux temporaires, qui portent le nom d’un membre. `others` : `{ messages, voice_minutes }`, tout le reste (salon hors de sa vue, salon 18+ fermé pour elle, salon vocal temporaire, salon supprimé), sans dire ni combien ni lesquels, toujours présent même à zéro.
    - `invites` : `{ vanity, code?, arrivals, kept_week_percent }`. `code` seulement si `manages`. Une adresse personnalisée porte `vanity: true`.
    - `hours` : 168 nombres, du lundi 0 h au dimanche 23 h, à l’heure de la personne qui lit, arrondis au multiple de 5 inférieur.
    - `offsets` : décalage avec UTC en minutes au début de la période, puis ses changements : `120,1792890000:60`. Vide : UTC. Une heure UTC va dans la case où tombe son milieu ; à Katmandou (+5 h 45), 18 h–19 h UTC tombe dans la case de 0 h. Valeur illisible : 400.
- `PUT /guilds/{id}/insights` `{ enabled, keep_days, updated_at }` (`MANAGE_GUILD`, 20 par minute) : `keep_days` vaut 30, 90, 180 ou 365. 403 `40183` : quelqu’un a changé ces réglages depuis la lecture. `enabled: false` **efface** toutes les statistiques du serveur. Une durée plus courte efface tout de suite les jours plus anciens. Renvoie `settings` ; journal d’audit `insights_update`.
- `GET /guilds/{id}/insights/export.csv` : mêmes droits et mêmes paramètres, 10 par minute. UTF-8 avec BOM, `;`, fins de ligne CRLF, textes entre guillemets. Un texte qui commence par `=`, `+`, `-`, `@` (même après un espace, un guillemet ou un caractère invisible), une tabulation ou un retour reçoit une apostrophe devant, pour qu’un tableur ne l’exécute pas ; de même après une virgule, un point-virgule, une tabulation ou un retour dans le texte, si le tableur coupe les colonnes à cet endroit ; là, `+` et `-` n’en reçoivent une que si la suite du texte contient `(`, `[`, `|`, `!`, `=` ou `@`, pour laisser intact un nom comme « général, -18 ». Le fichier dit exactement ce que dit l’écran de la même personne, « moins de 5 » et « 5 ou plus » compris.

Ce qui compte comme un message : un envoi d’une personne dans un salon ou un fil de serveur (un fil compte dans son salon), un message programmé au moment où il part, un sondage, un message transféré, un message à durée limitée, et la carte publiée au nom de la personne qui lance une activité. Jamais un robot, un webhook, une automatisation, une annonce relayée, un message système ni un message privé. Une arrivée est l’entrée d’une personne dans le serveur, une candidature seulement une fois acceptée ; partir puis revenir compte deux arrivées, dont une seule est restée. `GET /users/@me/export` porte `invite_waits` : `{ guild_id, code, day }`, l’attente décrite dans le guide d’administration (section 27).

Migration `0080_j65a_insights.sql` : six tables vides, une colonne de `guild_applications`, trois déclencheurs ; aucun serveur ne commence à compter.

## AutoMod par l’IA de l’instance (J65b)

Éteint à deux niveaux : `automod` de `/admin/instance-ai`, puis `enabled` de chaque règle. Aucune de ces routes n’accepte un jeton de robot.

- `trigger_type: "ai_policy"` sur `/guilds/{id}/automod/rules` (3 par serveur, dans la limite de 25) : `trigger_metadata` `{ policy (1 à 400 caractères), min_confidence (70 à 95, 85 par défaut), fallback ("allow" par défaut, ou "hold"), adult_channels (faux par défaut) }`. Actions : `block_message`, ou `delete_message` (réservée à ce déclencheur), jamais les deux ; `send_alert`, obligatoire sans `block_message` ; `timeout`.
    - `POST` : la règle est toujours créée éteinte, quel que soit `enabled`. 403 `40190` si l’AutoMod par l’IA n’est pas ouvert sur l’instance.
    - `PATCH` : `updated_at` lu est obligatoire (400 sans lui, 403 `40183` s’il est périmé), sauf pour `{ enabled: false }` seul, qui réussit toujours. Activer une règle quand le moteur est extérieur : 403 `40189` sans `confirm_external: true`.
- `GET /guilds/{id}/automod/ai` (`MANAGE_GUILD`, 60 par minute) → `{ gate, place?, rules_max, since, rules }`. `gate` : `open`, `not_configured`, `not_allowed`, `awaiting_admin`. `place` : `machine`, `network`, `external`, `unverified`. `rules` : `{ rule_id, awaiting_team, read, matched, silences: { slow, absent, busy, invalid }, last_silence?, last_silence_at?, wait_p95_ms?, waits, false_positives }`, comptés depuis `since` (démarrage), sauf `false_positives`. L’adresse et le modèle ne sont jamais donnés.
- `GET /guilds/{id}/automod/notice` (tout membre, 60 par minute) → `{ place?, ai_pause?, automod_channel_ids, summaries }` : les salons lus parmi ceux que la personne voit. Rien d’actif : liste vide, `summaries: false`, sans `place`. `ai_pause: "awaiting_admin"` : liste vide et `summaries: false` aussi, car rien n’est lu avant l’accord. Ni consigne, ni nom de règle.
- `POST /guilds/{id}/automod/rules/{rule_id}/test` `{ content }` (`MANAGE_GUILD`, 10 par minute, 4 000 caractères) → `{ silence?, matched, triggers, confidence, min_confidence, reason, duration_ms }`. Marche sur une règle éteinte ; ne publie, ne compte et ne sanctionne rien.
- `PATCH /channels/{id}/messages/{message_id}/automod` `{ false_positive }` (`MANAGE_MESSAGES` dans le salon d’alertes, 30 par minute) → l’alerte. 404 si le message n’est pas une alerte de l’IA. Journal d’audit `automod_alert_review`.
- Avant la publication : une règle avec `block_message` attend 2 secondes au plus, tous appels compris ; elle répond 400 `40034` comme les autres règles, ou 403 `40191` quand l’IA ne répond pas et que `fallback` vaut `hold`. Les droits de l’auteur, son exclusion et le mode lent sont relus après cette attente. Après la publication : les autres règles lisent dans une file, 5 secondes par message ; avant d’agir, le serveur relit la règle, le réglage de l’instance, le salon, l’auteur et le texte, et abandonne le verdict si l’un a changé. Une publication de forum supprimée ainsi garde son fil, fermé, sous le titre « Message retiré par AutoMod ».
- Tour de lecture : deux appels à la fois ; une personne fait lire un message à la fois, un serveur garde un seul créneau dès qu’un autre serveur s’en sert. Une lecture après publication rend son créneau à un message qui attend d’être publié et reprend ensuite (le même texte peut alors être demandé deux fois) ; après trois messages passés devant elle, elle va jusqu’au bout. Sans tour à temps (30 secondes par règle après publication) : `busy`, puis `fallback`.
- Jamais lus : une carte `rcord://activity/…` ou `rcord://game/…` seule dans un message, que rcord écrit au nom d’une personne. Dans les résumés de conversations, une alerte AutoMod compte comme un message sans texte : son extrait ne part pas à l’IA.
- `GET /channels/{id}/summaries` gagne `ai_pause?` : `state` reste `active` et les sujets déjà écrits sont rendus.
- Appel à l’IA : même client et mêmes gardes que les résumés. Un message par appel, dans `<<<MESSAGE-{nonce}>>>` … `<<<FIN-{nonce}>>>`, en JSON `{ message }` ; réponse exacte `{ matched, confidence (0 à 1), reason }`, sinon le verdict est jeté (`invalid`). `confidence` est arrondie au pourcent inférieur. Un même texte pour une même version de règle n’est demandé qu’une fois en 10 minutes.
- `GET` et `PATCH /admin/instance-ai` gagnent `automod`, `external`, `external_confirmed` et `external_epoch` (lecture seule tous deux), `engine?` `{ place, place_reason, service? }` (`address`, `declared`, `model_name`, `engine`, `silent` ; `service`, depuis le lot 5, est l’hôte extérieur annoncé par le moteur), `external_service?` (lecture seule, lot 5 : l’hôte pour lequel l’accord a été donné ; si le moteur en annonce un autre, l’accord ne vaut plus et rien ne part), `ai_pause?` (lecture seule) ; `PATCH` accepte `confirm_external: true`. Activer l’IA ou l’AutoMod vers un moteur extérieur sans cet accord : 403 `40189`, rien n’est enregistré. `rcord-cli admin instance-ai --automod … --external … --confirm-external`.
- Codes : `40189` service extérieur à confirmer, `40190` AutoMod par l’IA indisponible, `40191` message retenu faute de réponse. Journal d’audit : `automod_delete_message` (acteur nul, cible : l’auteur), `automod_alert_review`.
- Un modèle de serveur garde `policy` ; la règle importée arrive éteinte.

Migration `0081_j65b_ai_policy.sql` : `automod_rules` reconstruite (nouveau déclencheur, `outside_ack`), cinq colonnes de `automod_alerts` ; aucune règle existante ne change.

## Se connecter avec rcord : serveur d’autorisation OAuth 2.0 (J66a)

Un site ou un logiciel envoie la personne sur la page `/oauth2/authorize` de l’instance ; elle accepte ou refuse ; le site échange le code reçu contre des jetons. Référence Discord : `docs/parite/connexion-oauth-j66a.md`.

### Page d’autorisation

`/oauth2/authorize?client_id=&redirect_uri=&response_type=code&scope=&state=&code_challenge=&code_challenge_method=S256`

- `client_id` : identifiant de l’application. `redirect_uri` : une adresse enregistrée, comparée lettre par lettre ; pour `http://127.0.0.1`, `http://[::1]` et `http://localhost`, seul le port est libre. `state` : 1 024 caractères au plus, sans caractère de contrôle, rendu tel quel. Un paramètre répété est refusé.
- PKCE : `S256` seulement ; obligatoire pour une application publique (sans secret). `code_challenge` sans `code_verifier` à l’échange, ou l’inverse, est refusé.
- `scope`, séparées par une espace : `identify` ; `email`, `guilds` et `guilds.members.read`, toujours avec `identify` ; `bot` ; `applications.commands` : avec `bot`, rien de plus (ses commandes arrivent déjà) ; sans `bot`, installe l’application pour la personne (J66b), seule ou avec `identify`. Toute autre portée, `guilds applications.commands` compris : `invalid_scope`. `applications.commands` demandée à une application qui ne s’installe pas pour une personne : 403 `40197` quand elle est seule, `invalid_scope` avec `identify`.
- `bot` accepte `permissions` (masque), `guild_id` et `disable_guild_select=true`. `scope=bot` seul installe le robot et ne renvoie vers aucun site ; `bot` avec `identify` installe, puis renvoie un code, `guild_id` et `permissions`.
- L’écran est toujours montré, même si l’accord existe déjà ; `prompt` est ignoré. Rien ne part vers le site avant un clic : une application inconnue ou une adresse non enregistrée s’affiche chez rcord, une demande mal formée aussi, avec un bouton pour retourner sur le site.
- Retour : `code`, `state`, `iss` (RFC 9207), ou `error` (`access_denied`, `invalid_request`, `invalid_scope`, `unsupported_response_type`), `state`, `iss`.
- Le dernier accord remplace le précédent : décocher un droit le retire aussi aux jetons déjà remis à cette application.

### Jetons

- `POST /oauth2/token`, formulaire `application/x-www-form-urlencoded` seulement. L’application s’authentifie par l’en-tête `Authorization: Basic` ou par `client_id` et `client_secret` dans le corps ; une application publique envoie `client_id` seul.
    - `grant_type=authorization_code` avec `code`, `redirect_uri` (la même) et `code_verifier`. Un code dure 60 secondes et sert une fois ; le rejouer ferme la connexion qu’il a ouverte.
    - `grant_type=refresh_token` avec `refresh_token`, et `scope` pour demander moins de droits. Chaque renouvellement remplace les deux jetons ; rejouer un ancien jeton de rafraîchissement ferme toute la connexion.
    - Réponse : `{ access_token, token_type: "Bearer", expires_in: 3600, refresh_token, scope }`. Lisez `scope` : la personne a pu refuser un droit. Le jeton de rafraîchissement dure 30 jours, repoussés à chaque renouvellement.
- `POST /oauth2/token/revoke` (RFC 7009) avec `token` : ferme la connexion de ce jeton, 200 même pour un jeton inconnu.
- Erreurs (RFC 6749) `{ error, error_description }` : `invalid_request`, `invalid_client` (401), `invalid_grant`, `invalid_scope`, `unsupported_grant_type`, `temporarily_unavailable` (429 avec `Retry-After`), `server_error`. Les échecs sont comptés par application et par adresse : 30 d’affilée, puis un toutes les 10 secondes.
- `GET /.well-known/oauth-authorization-server` : métadonnées (RFC 8414).

### Lire le compte

`Authorization: Bearer rcord_oat_…`, 401 `invalid_token` ou 403 `insufficient_scope` avec `WWW-Authenticate`.

- `GET /oauth2/users/@me` (`identify`) → `{ id, username, display_name, avatar_url, banner_url, email?, verified? }`. `email` n’est présent que si l’adresse est vérifiée et que la personne l’a accepté ; sinon rien ne dit pourquoi.
- `GET /oauth2/users/@me/guilds` (`guilds`) → `[{ id, name, icon_url, banner_url, owner, permissions }]`, les serveurs dont la personne est membre au moment de la lecture. Aucun salon.
- `GET /oauth2/users/@me/guilds/{guild_id}/member` (`guilds.members.read`) → `{ guild_id, user_id, nick, role_ids, joined_at }`, 404 si elle n’en est pas membre.
- Un jeton OAuth n’ouvre aucune autre route : 403 partout ailleurs, 401 s’il est fini. Le gateway et la voix le refusent.

Un accès tombe aussitôt, avec ses codes et ses jetons, quand la personne le révoque, quand son mot de passe change (par elle, par e-mail ou code de secours, par un administrateur ou `rcord-cli`), quand son compte est suspendu ou supprimé, quand l’application est supprimée, quand le propriétaire de l’application est suspendu ou supprimé, et après une restauration de sauvegarde. Un compte protégé ne partage ni son adresse ni ses serveurs ; l’application reçoit la même réponse que si la personne avait refusé. Quand un compte devient protégé, les accès qui portaient un de ces droits tombent comme s’ils étaient révoqués ; les autres restent.

### Navigateur

`/oauth2/token`, `/oauth2/token/revoke`, `/oauth2/users/@me…` et les métadonnées répondent à toutes les origines (`Access-Control-Allow-Origin: *`), sans cookie. Les autres routes gardent leur règle.

### Écrans de rcord (session d’une personne)

- `POST /oauth2/authorize/preview` : la demande (sans `state`) → `{ account_id, application_id, name, description, icon_url, verified, scopes, returns_to?, fault?, email?, sheltered, personal? }`. 404 application inconnue, 400 `40193` adresse non enregistrée. `personal` (J66b) : `{ account_id, verified, installed? }` quand la demande installe l’application pour la personne.
- `POST /oauth2/authorize` : la demande, `state?`, `account_id` (le compte affiché ; 403 `40194` si un autre répond), `accepted`, `shown?` (`{ name, icon_url, verified }`, l’application telle qu’elle était affichée ; 403 `40183` si elle a changé depuis, rien n’est accordé), `share_email`, `share_guilds`, `guild_id?`, `permissions?` (celles que l’écran montrait ; absentes quand il disait que le robot est déjà dans le serveur : 403 `40183` s’il n’y est plus, rien n’est accordé) → `{ location?, installed_in?, installed_for_you? }`. 403 `40195` au-delà de 100 applications autorisées. **La page d’accord coupe le lien avec la page qui l’ouvre** (`Cross-Origin-Opener-Policy: same-origin`) : un site qui l’ouvre dans une petite fenêtre ne reçoit rien par `window.opener`. Utilisez une redirection ordinaire vers `redirect_uri`.
- `GET /oauth2/authorizations` → `[{ application_id, name, icon_url, verified, scopes, created_at, last_used_at? }]` ; `DELETE /oauth2/authorizations/{application_id}` révoque et rend la liste. Événement `OAUTH_AUTHORIZATIONS_UPDATE` (`{}`) aux appareils de la personne.
- `GET` et `PUT /applications/{id}/oauth2` (propriétaire) : `{ redirect_uris, public_client, version }`, dix adresses de 512 caractères au plus, en `https://` (ou `http://` vers la machine de la personne), sans `#`, sans nom ni mot de passe. 403 `40183` : modifié ailleurs depuis la lecture. Une adresse retirée rend ses codes en attente inutilisables. Passer en application publique efface le secret.
- `POST /applications/{id}/oauth2/reset-secret` `{ version }` → `{ client_secret, settings }`, montré une fois.

Migration `0086_j66a_oauth_provider.sql` : quatre colonnes d’`applications`, tables `oauth_grants`, `oauth_codes` et `oauth_logins`. Export du compte : `authorized_applications`.

## Applications personnelles (J66b)

Une personne installe une application pour elle-même et s’en sert partout où elle peut écrire. Le robot de l’application n’entre nulle part. Référence Discord : `docs/parite/applications-personnelles-j66b.md`.

### Ce qu’une application déclare

- `integration_types` d’une application (`Application`, `PATCH /applications/{id}`, propriétaire) : `guild_install`, `user_install` ou les deux ; `["guild_install"]` au départ. Retirer `user_install` la retire aussitôt à toutes les personnes. Le portail l’appelle « Installations possibles ».
- `integration_types` d’une commande (`PUT /applications/{id}/commands`) : facultatif, par défaut ceux de l’application. Une commande propre à un serveur n’accepte pas `user_install`.
- `contexts` d’une commande : `guild` (par défaut), `private_channel` (messages privés et groupes, demande `user_install`), `bot_dm` (bot officiel seulement). Refus 400 : liste vide, doublon, valeur inconnue, combinaison impossible.

### Installer pour soi

- `GET /applications/{id}/install` porte `integration_types` et `personal?` (`{ account_id, verified, installed? }`), absent quand l’application ne s’installe pas pour une personne.
- `GET /users/@me/applications` → `[{ application_id, bot_user_id, name, description, icon_url, verified, command_count, installed_at }]`.
- `POST /users/@me/applications` `{ application_id, account_id, shown: { name, icon_url, verified } }` → la liste. `account_id` est le compte affiché (403 `40194` si un autre répond), `shown` l’application telle qu’elle était affichée (403 `40183` si elle a changé, rien n’est installé). Déjà installée : 200 sans effet. 403 `40197` : elle ne s’installe pas pour une personne en ce moment. 403 `40198` au-delà de 50. 20 demandes par minute.
- `DELETE /users/@me/applications/{application_id}` → la liste. Les jetons d’interaction en cours meurent aussitôt.
- Ces routes sont fermées aux robots et aux jetons OAuth. L’auteur d’une application ne sait ni qui l’a installée, ni combien de personnes.
- Une installation tombe dans l’écriture même de l’événement : application supprimée ou qui ne le propose plus, propriétaire suspendu ou supprimé, compte supprimé, compte devenu protégé. `rcord-cli admin restore` les efface toutes.

### Commandes

- `GET /guilds/{id}/commands` et `GET /dms/{id}/commands` ajoutent les commandes personnelles de la personne, avec `personal: true`. Personne d’autre ne les voit. Si le robot est membre du serveur et que la commande y est offerte, seule celle du serveur paraît, avec ses contrôles : un refus ne bascule jamais vers l’installation personnelle.
- `POST /interactions` : mêmes corps qu’avant ; la réponse 202 porte `personal: true`. `default_member_permissions` s’applique aussi à une commande personnelle dans un serveur.
- Refus : conversation secrète `40037` ; demande de messages en attente `40160` ; personnes qui se bloquent, comme pour un message ; robot banni du serveur, ou membre qui ne voit pas le salon : `40045` ; application hors ligne `40041` ; conversation avec un robot ou notes personnelles `40048` ; application désinstallée 404.
- Une application garde 512 interactions personnelles en attente au plus, à part de celles des serveurs.

### Ce que l’application reçoit

`INTERACTION_CREATE` : `id`, `token`, `application_id`, `channel_id`, `guild_id` ou `dm_id`, `context` (absent dans un serveur), `integration_type: "user_install"`, `locale` (`"fr"`), `app_permissions: 0`, `user` (identité publique : ni biographie, ni bannière, ni statut) et `data`.

- Options : ce que la personne a tapé ; une personne, un rôle ou un salon arrive par son identifiant, sans nom.
- Clic droit sur une personne : son identité publique, sans rôle, pseudo, permission ni date d’arrivée. Clic droit sur un message : son texte et l’identité publique de son auteur, sans fichier, embed, réponse ni message voisin.
- Aucune autre route ne s’ouvre : historique, membres, salons, gateway et vocal répondent comme à un robot étranger au serveur.

### Répondre

Routes et délais habituels (`/interactions/{id}/{token}/…`), avec cinq messages de suivi au plus (`40089`).

- **Une réponse publique est jugée comme un message de la personne**, au moment où elle part : écrire dans le salon, fichiers, mentions générales, mode lent, exclusion temporaire, règlement, retenue anti-raid, AutoMod et ses sanctions.
- Sans `USE_EXTERNAL_APPS` dans le salon, la réponse n’est visible que par la personne. L’application reçoit le même reçu : rien ne le lui dit. Avec un fichier, elle est refusée.
- Une mention se fait par identifiant (`<@id>`, `<@&id>`) ou par `@everyone` et `@here`. Un nom écrit avec `@` reste du texte : le transformer donnerait à l’application l’identifiant d’un membre ou d’un rôle. L’AutoMod compte toutes les mentions écrites, connues du serveur ou non, et un emoji de serveur garde le nom que l’application lui a donné : ni un refus ni un emoji ne lui apprennent qui est membre.
- Un clic sur un bouton de la réponse lui renvoie son texte, un emoji de serveur ramené à `:nom:`, un fichier désigné par `attachment://nom`.
- La réponse revient à la personne partout où un auteur compte : bannissement avec suppression, signalement (`target_user_id` rend la personne, même si le corps nomme le robot), journal d’audit, `author_id` de la recherche, export (`app` décrit la commande).
- Le reçu ne rend que ce que l’application a écrit : le texte corrigé, les adresses des fichiers et l’état du message n’y sont pas. Ses fichiers n’ont jamais `sensitive` ; `spoiler` n’y est que si leur nom commence par `SPOILER_` ou si la mise en page les masque. Un voile demandé par `attachments[].spoiler` est appliqué, mais pas rendu.
- Un refus vaut toujours 403 `40196`, sans raison. La personne la reçoit par `INTERACTION_REFUSED` (`docs/protocol/gateway.md`).
- Le jeton meurt (404) dès que la personne quitte le serveur, perd le salon, retire l’application, est exclue du serveur ou supprime son compte.
- `app.interaction.personal: true` marque le message ; les clients l’affichent sous « Utilisé par <nom> ». La personne peut le supprimer.
- **Seule la personne qui a lancé la commande peut utiliser les boutons et les menus** de la réponse ; les autres reçoivent 403 `40199`.

### Droit « Utiliser des applications externes »

`USE_EXTERNAL_APPS` (`1 << 24`), propre aux salons, dans les permissions de départ de `@everyone`. Refusée à la mise à jour dans les salons déjà fermés aux robots ou à `@everyone` (guide d’administration, section 13). `ALL` vaut désormais `(1 << 25) - 1`. Un modèle de serveur plus ancien ne la donne à personne.

Codes : `40196` réponse non remise, `40197` installation impossible, `40198` 50 applications, `40199` boutons réservés. Migrations `0087_j66b_user_apps.sql` et `0088_j66b_closed_rooms.sql`. Export du compte : `personal_applications` (application, nom, date).

## Composants v2 (J67a)

Un robot compose un message avec des blocs. Référence Discord : `docs/parite/composants-v2-j67a.md`.

### Envoyer

`flags: 32768` (`IS_COMPONENTS_V2`) et l’arbre dans `components`, sur `POST /channels/{id}/messages`, `POST /threads/{id}/messages`, les réponses et suivis d’interaction, et `POST /webhooks/{id}/{token}`. `content`, `embeds`, `poll` et `sticker_ids` restent vides (400 `40200` sinon). Avec ce drapeau, `flags` vaut exactement 32768 : une valeur qui porte un autre bit est refusée (400 `40200`), car `ephemeral` et `silent` sont des champs à part. Sans le drapeau, `flags` est ignoré et `components` garde le sens d’avant : des rangées de boutons et de menus.

```json
{
  "flags": 32768,
  "components": [
    {
      "type": "container",
      "accent_color": 5763719,
      "components": [
        { "type": "text_display", "content": "## Menu du soir" },
        {
          "type": "section",
          "components": [{ "type": "text_display", "content": "**Pizza maison**" }],
          "accessory": { "type": "thumbnail", "media": { "url": "attachment://pizza.png" }, "description": "Une pizza ronde" }
        },
        { "type": "separator", "divider": true, "spacing": "large" },
        { "type": "media_gallery", "items": [{ "media": { "url": "attachment://dessert.png" }, "spoiler": true }] },
        { "type": "file", "file": { "url": "attachment://recette.txt" } },
        { "type": "action_row", "components": [{ "type": "button", "style": "success", "label": "Réserver", "custom_id": "menu:part" }] }
      ]
    }
  ]
}
```

| Composant | Champs | Où |
|---|---|---|
| `container` | `components`, `accent_color?` (0 à 16 777 215), `spoiler?` | à la racine |
| `section` | `components` (1 à 3 `text_display`), `accessory` (`thumbnail` ou `button`) | racine ou conteneur |
| `text_display` | `content` (Markdown) | racine, conteneur ou section |
| `media_gallery` | `items` (1 à 10 : `media.url`, `description?`, `spoiler?`) | racine ou conteneur |
| `file` | `file.url` (`attachment://nom`), `spoiler?` | racine ou conteneur |
| `separator` | `divider?` (`true`), `spacing?` (`small` ou `large`) | racine ou conteneur |
| `action_row` | `components` (5 boutons ou un menu) | racine ou conteneur |
| `thumbnail` | `media.url`, `description?`, `spoiler?` | accessoire d’une section |

Bornes, contrôlées par le serveur et par les deux SDK : 40 composants (les médias d’une galerie ne comptent pas), 3 niveaux, 4 000 caractères pour tous les `text_display` réunis, 1 024 par `description`, `custom_id` unique dans le message, 64 Kio de JSON. Un type de composant inconnu est refusé ; un champ inconnu est ignoré.

Médias : `attachment://nom` désigne un fichier de ce message (image pour une vignette, image ou vidéo pour une galerie) ; une adresse de média déjà donnée par ce serveur est acceptée aussi. Toute autre adresse est refusée (400 `40201`) : un lecteur ne contacte jamais un autre site. Un `spoiler` posé sur un composant marque aussi le fichier. Un fichier que rien ne cite s’affiche sous la mise en page.

### Lire

- `flags` (absent quand il vaut 0) et `app.layout`, l’arbre tel qu’il a été envoyé. `app.components` et `app.embeds` sont absents.
- `content` porte un texte lisible tiré des blocs, dans l’ordre : textes, puis `Média : <description>`. Chaque ligne d’un bloc masqué y est entre `||`, sans sa mise en forme. Un message sans aucun texte donne une phrase, « Message mis en page par une application : 2 médias, 1 bouton. » C’est ce texte que lisent la recherche, l’export, les notifications, les résumés et une application plus ancienne.
- Sans l’intent `MESSAGE_CONTENT`, `app.layout` est retiré avec le reste.

### Modifier

- Le drapeau ne se retire plus (400 `40202`). Il n’est pas à renvoyer : `components` seul suffit, et remplace tout l’arbre.
- Un message classique du robot passe en v2 si la modification porte le drapeau ; refusé s’il a un sondage ou un autocollant.
- `attachments` nomme les fichiers à garder ; absent, tous restent ; `[]` les retire tous, y compris dans `update_message`, où cette liste vide était ignorée avant J67a. Retirer un fichier encore cité est refusé (400 `40201`). Un message privé garde les fichiers avec lesquels il est parti, comme avant.
- Deux modifications en même temps : la dernière écrite gagne en entier, texte, arbre et fichiers ensemble.

### Cas particuliers

- **Webhook** : pas de fichier, boutons lien seulement (400 `40200`).
- **Réponse éphémère** : même arbre, sans fichier (400 `40111`), dans la mémoire du serveur.
- **Application personnelle** : une réponse publique est jugée comme un message de la personne ; un clic lui renvoie son arbre, les fichiers désignés par `attachment://nom`. Le clic droit sur un message n’envoie que son texte lisible.
- **AutoMod** : textes, descriptions, noms et adresses des boutons sont lus, et un mot coupé entre deux textes est recollé, même si un bouton ou une image les sépare. Un mot coupé par un texte fait seulement de ponctuation ou d’emojis ne l’est pas, comme dans un message classique.
- **Mentions** : par identifiant, bloc par bloc ; un nom écrit avec `@` reste du texte.

Codes : `40200` mise en page refusée, `40201` média refusé, `40202` drapeau définitif. Aucune migration : l’arbre est rangé dans la colonne des composants, et un message classique garde exactement la même forme.

## Adresse et parts d’un robot (J67b)

`GET /gateway/bot`, avec `Authorization: Bot <jeton>`. Une personne reçoit 403.

```json
{
  "url": "/gateway",
  "shards": 1,
  "session_start_limit": { "total": 1000, "remaining": 998, "reset_after": 86300000, "max_concurrency": 2 }
}
```

- `url` : chemin de la connexion, à la suite de l’adresse de l’instance (`wss://exemple.fr` + `/gateway`). Le serveur ne devine pas son adresse publique.
- `shards` : une part par tranche de 1 000 serveurs, une au moins, `RCORD_BOT_MAX_SHARDS` au plus (64 par défaut).
- `session_start_limit` : `Identify` avec `shard` encore permis par fenêtre de 24 heures. `reset_after` est en millisecondes ; il vaut 0 tant que rien n’a été compté. `max_concurrency` : parts qui peuvent démarrer ensemble, toutes les 5 secondes.
- La réponse n’est jamais mise en cache (`Cache-Control: no-store`). La route compte dans la limite REST du robot.

Code `40203` : opcode 4 (voix) envoyé sur une autre part que celle du serveur ; il arrive par `VOICE_STATE_REFUSED`, pas par le REST. Le reste est dans [gateway.md](gateway.md), « Robots sur plusieurs connexions (J67b) ».
