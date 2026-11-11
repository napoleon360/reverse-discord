# API REST

Préfixe `/api/v1`. JSON. Authentification : `Authorization: Bearer <token>` (session opaque en base, révocable).

| Méthode | Chemin | Auth | Règle d’accès |
| --- | --- | --- | --- |
| POST | `/auth/register` | non | |
| POST | `/auth/login` | non | |
| POST | `/auth/logout` | oui | |
| GET | `/users/me` | oui | |
| GET/POST | `/guilds` | oui | |
| GET | `/guilds/{id}` | oui | membre |
| GET | `/guilds/{id}/members` | oui | membre |
| GET | `/guilds/{id}/channels` | oui | membre |
| POST | `/guilds/{id}/channels` | oui | `MANAGE_CHANNELS` |
| GET/POST | `/channels/{id}/messages` | oui | membre |
| PATCH | `/channels/{id}/messages/{id}` | oui | auteur |
| DELETE | `/channels/{id}/messages/{id}` | oui | auteur ou `MANAGE_MESSAGES` |
| GET | `/channels/{id}/messages/{id}/attachments` | oui | membre |
| POST | `/guilds/{id}/invites` | oui | membre |
| POST | `/invites/{code}` | oui | |
| POST | `/uploads` | oui | auteur du message, `ATTACH_FILES` |
| GET | `/attachments/{id}` | oui | membre |
| POST | `/voice/join` | oui | membre, `CONNECT` |
| POST | `/voice/leave` | oui | |
| GET | `/metrics` | non | |
| GET | `/health` | non | |

Mots de passe : Argon2id. Identifiants : snowflakes (`rcord-proto::ids`).

## Codes de réponse

| Code HTTP | Cas |
| --- | --- |
| 400 | entrée invalide |
| 401 | session absente, révoquée ou expirée ; identifiants de connexion incorrects |
| 403 | membre de la guilde sans la permission requise |
| 404 | ressource inconnue, ou guilde dont l’appelant n’est pas membre |
| 413 | fichier ou corps de requête trop volumineux |
| 429 | limite de débit atteinte |
| 503 | service momentanément indisponible (hachage saturé) |

## Entrées

- `POST /auth/register` : `username` de 2 à 32 caractères (lettres, chiffres, `_`, `-`, `.`), `password` de 8 à 128 caractères. Un nom déjà pris répond 400.
- Noms de guilde et de salon : 1 à 64 caractères après suppression des espaces de début et de fin.
- Messages : `content` de 1 à 4000 caractères après la même suppression ; `reply_to` facultatif, message non supprimé du même salon.
- `POST /guilds/{id}/invites` : corps facultatif `{ "max_uses": 1..10000, "ttl_secs": 1..2592000 }`. Le code renvoyé fait 16 caractères hexadécimaux. `POST /invites/{code}` répond 404 pour un code inconnu, expiré ou épuisé.
- `POST /uploads` : `multipart/form-data` avec un champ texte `message_id` et un champ `file` unique de 1 octet à 10 Mio ; 10 pièces jointes au plus par message. La réponse et `GET …/attachments` renvoient `{ id, message_id, filename, content_type, size_bytes, url }`.
- `GET /attachments/{id}` renvoie le fichier avec `Content-Disposition: attachment` ; l’en-tête `Authorization` reste obligatoire.
- `POST /voice/join` : `{ "guild_id", "channel_id" }`, salon vocal de la guilde. La réponse contient `guild_id`, `channel_id`, `ssrc`, `participants` (membres déjà dans le salon et joignables par le gateway, à qui envoyer une offre WebRTC, voir `gateway.md`) et `ice_servers` (`RCORD_STUN_SERVERS`). `endpoint` et `token` désignent le SFU UDP et valent `null` quand `RCORD_VOICE_TOKEN_SECRET` est vide. L’appel inscrit l’utilisateur dans le salon et diffuse `VOICE_STATE_UPDATE`.
- `POST /voice/leave` retire l’utilisateur de son salon vocal ; sans effet s’il n’y est pas.
- `POST /guilds`, `POST /invites/{code}` et `POST /guilds/{id}/channels` émettent aussi `GUILD_CREATE` (pour l’appelant) ou `CHANNEL_CREATE` (pour la guilde) sur le gateway.

## Limites de débit

Toutes les routes sauf `/health` passent d’abord par un seau à jetons par adresse IP : rafale de 120 requêtes, recharge de 20 par seconde, HTTP 429 avec `Retry-After` au-delà. L’adresse est celle du pair TCP ; si ce pair est local (proxy sur la même machine), c’est la dernière entrée de `X-Forwarded-For`.

Les actions ci-dessous ont en plus un compteur par fenêtre fixe. Les deux tables vivent en mémoire du processus, repartent de zéro au redémarrage et sont bornées à 10 000 clés chacune : quand une table est pleine, les entrées les moins sollicitées sont évincées pour faire place aux nouvelles, et les clés déjà bloquées restent bloquées.

| Action | Limite | Clé |
| --- | --- | --- |
| `POST /auth/login` | 10 par 5 minutes | nom d’utilisateur |
| `POST /voice/join` | 20 par minute | utilisateur |
| `POST /channels/{id}/messages` | 20 par 10 secondes | utilisateur |
| `POST /uploads` | 30 par 10 minutes | utilisateur |
| `POST /guilds/{id}/invites` | 20 par 10 minutes | utilisateur |
| `POST /invites/{code}` | 20 par minute | utilisateur |
