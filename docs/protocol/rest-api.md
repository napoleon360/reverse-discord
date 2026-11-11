# API REST

Préfixe `/api/v1`. JSON. Authentification : `Authorization: Bearer <token>` (session opaque en base, révocable).

| Méthode | Chemin | Auth | Règle d’accès |
| --- | --- | --- | --- |
| POST | `/auth/register` | non | |
| POST | `/auth/login` | non | |
| POST | `/auth/logout` | oui | |
| GET/PATCH | `/users/me` | oui | |
| GET | `/users/{id}` | oui | |
| GET/POST | `/friends` | oui | |
| PUT/DELETE | `/friends/{user_id}` | oui | |
| PUT | `/friends/{user_id}/block` | oui | |
| GET/POST | `/dms` | oui | ami ou guilde commune (1 à 1), amis (groupe) |
| GET | `/dms/{id}` | oui | destinataire |
| GET/POST | `/dms/{id}/messages` | oui | destinataire |
| GET/POST | `/guilds` | oui | |
| GET | `/guilds/{id}` | oui | membre |
| GET | `/guilds/{id}/members` | oui | membre |
| GET | `/guilds/{id}/channels` | oui | membre |
| POST | `/guilds/{id}/channels` | oui | `MANAGE_CHANNELS` |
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
| GET | `/channels/{id}/pins` | oui | `VIEW_CHANNEL` dans le salon |
| PUT/DELETE | `/channels/{id}/pins/{message_id}` | oui | `MANAGE_MESSAGES` dans le salon |
| GET | `/channels/{id}/permissions` | oui | membre |
| GET | `/channels/{id}/overwrites` | oui | membre |
| PUT/DELETE | `/channels/{id}/overwrites/{target_id}` | oui | `MANAGE_CHANNELS` |
| GET | `/channels/{id}/messages/{id}/attachments` | oui | membre |
| POST | `/guilds/{id}/invites` | oui | membre |
| POST | `/invites/{code}` | oui | |
| POST | `/uploads` | oui | auteur du message, `ATTACH_FILES` dans le salon |
| GET | `/attachments/{id}` | oui | membre |
| POST | `/voice/join` | oui | `CONNECT` dans le salon |
| POST | `/voice/leave` | oui | |
| GET | `/metrics` | non | |
| GET | `/health` | non | |

Mots de passe : Argon2id. Identifiants : snowflakes (`rcord-proto::ids`).

## Codes de réponse

| Code HTTP | Cas |
| --- | --- |
| 400 | entrée invalide |
| 401 | session absente, révoquée ou expirée ; identifiants de connexion incorrects |
| 403 | membre de la guilde sans la permission requise ; relation bloquée ; message privé vers un inconnu |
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

## Profils

Un utilisateur est `{ id, username, display_name, avatar_url, banner_url, bio, custom_status }`. `POST /auth/login`, `GET /users/me`, `GET /users/{id}`, `GET /guilds/{id}/members` et les listes d’amis ou de destinataires renvoient cette forme.

`PATCH /users/me` ne modifie que les champs présents dans le corps ; `null` ou une chaîne vide efface le champ. `display_name` : 32 caractères au plus. `bio` : 190 caractères au plus, retours à la ligne admis. `custom_status` : 128 caractères au plus, sur une ligne. `avatar_url` et `banner_url` : URL `http` ou `https` de 512 caractères au plus. Une valeur hors limites répond 400.

## Amis

Une relation est `{ user, kind, status }` avec `kind` parmi `pending_out`, `pending_in`, `friend`, `blocked` ; `status` (présence) n’est renseigné que pour un ami. Les deux lignes symétriques d’une demande sont écrites dans une même transaction.

- `GET /friends` : relations de l’appelant.
- `POST /friends` avec `{ "username" }` ou `{ "user_id" }` : crée `pending_out` chez l’appelant et `pending_in` chez la cible. Si la cible avait déjà envoyé une demande, les deux lignes passent à `friend`. Répond 400 pour soi-même ou pour un utilisateur que l’appelant a bloqué, 403 si la cible a bloqué l’appelant, 404 pour un utilisateur inconnu. 1000 relations au plus par utilisateur.
- `PUT /friends/{user_id}` : accepte une demande reçue (404 s’il n’y en a pas).
- `DELETE /friends/{user_id}` : refuse, annule, retire un ami ou débloque.
- `PUT /friends/{user_id}/block` : bloque ; la relation de l’autre utilisateur vers l’appelant est supprimée, sauf s’il l’a lui-même bloqué.

Chaque changement émet `FRIEND_UPDATE` vers les utilisateurs concernés.

## Messages privés

Un salon privé est `{ id, is_group, name, recipients }`, `recipients` comprenant l’appelant. Un message privé est `{ id, dm_id, author_id, content, edited }`.

- `POST /dms` avec `{ "recipient_ids": [...], "name" }`. Un seul destinataire : renvoie le salon 1 à 1 existant ou le crée ; il faut être ami avec lui ou partager une guilde, et qu’aucun des deux n’ait bloqué l’autre (403 sinon). De deux à neuf destinataires : crée un groupe, dont tous les destinataires doivent être des amis de l’appelant ; `name` est facultatif (64 caractères au plus).
- `GET /dms` : salons de l’appelant, du plus récemment actif au plus ancien.
- `GET /dms/{id}/messages?before=&limit=` : historique par pages de 1 à 100 messages (50 par défaut), du plus ancien au plus récent ; `before` remonte dans le temps.
- `POST /dms/{id}/messages` avec `{ "content" }` (1 à 4000 caractères) : émet `DM_MESSAGE_CREATE` vers chaque destinataire. Répond 403 dans un salon 1 à 1 dont l’un des deux membres a bloqué l’autre.

Un utilisateur qui n’est pas destinataire reçoit 404.

## Réactions et épingles

Un message porte `pinned` et `reactions`, liste de `{ emoji, count, me }` dans l’ordre de première apparition.

- `PUT` et `DELETE /channels/{id}/messages/{id}/reactions/{emoji}` : `emoji` encodé dans l’URL, 32 octets au plus, sans espace ni caractère ASCII seul. 20 emojis différents au plus par message. Les deux appels renvoient les compteurs à jour et émettent `REACTION_ADD` ou `REACTION_REMOVE` ; ajouter deux fois la même réaction est sans effet, retirer une réaction absente répond 404.
- `PUT` et `DELETE /channels/{id}/pins/{message_id}` : 50 messages épinglés au plus par salon ; émettent `CHANNEL_PINS_UPDATE` quand l’état change. Supprimer un message le désépingle.
- `GET /channels/{id}/pins` : messages épinglés, du plus récent au plus ancien.

## Rôles et permissions de salon

Un rôle est `{ id, guild_id, name, permissions, position, color, hoist }` : `color` est un entier RGB (0 à 16777215), `hoist` demande l’affichage séparé des membres, `position` va de 0 à 1000 et `permissions` est le masque de `rcord-proto::Permissions`. Les membres ont par défaut `VIEW_CHANNEL`, `SEND_MESSAGES`, `CONNECT`, `SPEAK`, `ATTACH_FILES` et `ADD_REACTIONS`.

- `POST /guilds/{id}/roles` et `PATCH …/roles/{role_id}` prennent `{ name, color, hoist, position, permissions }` ; à la modification, les champs absents sont conservés. 250 rôles au plus par guilde.
- Hiérarchie : en dehors du propriétaire, on ne crée, modifie, supprime ou attribue que des rôles de position strictement inférieure à celle de son rôle le plus haut, et on n’accorde que des permissions que l’on détient (403 sinon).
- `GET /guilds/{id}/member-roles` renvoie `[{ user_id, role_ids }]` ; `PUT` et `DELETE …/members/{user_id}/roles/{role_id}` attribuent ou retirent un rôle.
- `PUT /channels/{id}/overwrites/{target_id}` avec `{ "target_kind": "role" | "member", "allow", "deny" }`. `target_id` est un rôle de la guilde, l’identifiant de la guilde (tous les membres) ou un membre. `allow` et `deny` sont disjoints et limités aux permissions de salon (`ADMINISTRATOR`, `MANAGE_GUILD`, `MANAGE_CHANNELS`, `KICK_MEMBERS` et `BAN_MEMBERS` sont refusées) ; deux masques vides suppriment le réglage.
- Permissions effectives dans un salon : celles de la guilde (propriétaire et `ADMINISTRATOR` : toutes, sans réglage possible), puis le réglage « tous les membres », puis l’union des réglages des rôles du membre, puis son réglage personnel ; à chaque étape `deny` est retiré avant d’ajouter `allow`. Sans `VIEW_CHANNEL`, aucune permission n’est accordée. `GET /channels/{id}/permissions` renvoie `{ channel_id, permissions }` pour l’appelant.

## Recherche

`GET /guilds/{id}/search?q=&channel_id=&sort=&limit=&offset=` interroge l’index FTS5 `messages_fts`, tenu à jour par des déclencheurs SQL. `q` fait 1 à 256 caractères ; chaque mot est recherché comme préfixe, sans tenir compte de la casse ni des accents, et tous les mots doivent être présents. Les opérateurs de FTS5 saisis par l’utilisateur sont neutralisés. `sort` vaut `relevance` (BM25, par défaut) ou `date` ; `limit` va de 1 à 50 (25 par défaut), `offset` jusqu’à 5000. Seuls les salons où l’appelant a `VIEW_CHANNEL` sont parcourus ; `channel_id` restreint à un salon (404 s’il n’est pas visible). Réponse : `{ total, offset, limit, hits: [{ message, score }] }`.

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
| `POST /dms/{id}/messages` | compteur partagé avec les messages de salon | utilisateur |
| `POST /dms` | 30 par 10 minutes | utilisateur |
| `POST /friends` | 20 par 10 minutes | utilisateur |
| autres changements de relation | 60 par minute | utilisateur |
| `PATCH /users/me` | 10 par minute | utilisateur |
| réactions | 40 par 10 secondes | utilisateur |
| épingles | 30 par minute | utilisateur |
| rôles et réglages de salon | 60 par minute | utilisateur |
| `GET /guilds/{id}/search` | 30 par 10 secondes | utilisateur |
