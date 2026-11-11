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
| PATCH | `/guilds/{id}` | oui | `MANAGE_GUILD` |
| DELETE | `/guilds/{id}` | oui | propriétaire |
| PUT | `/guilds/{id}/owner` | oui | propriétaire |
| GET | `/guilds/{id}/members` | oui | membre |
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
| GET | `/channels/{id}/pins` | oui | `VIEW_CHANNEL` dans le salon |
| PUT/DELETE | `/channels/{id}/pins/{message_id}` | oui | `MANAGE_MESSAGES` dans le salon |
| GET | `/channels/{id}/permissions` | oui | membre |
| GET | `/channels/{id}/overwrites` | oui | membre |
| PUT/DELETE | `/channels/{id}/overwrites/{target_id}` | oui | `MANAGE_CHANNELS` |
| GET | `/channels/{id}/messages/{id}/attachments` | oui | membre |
| GET | `/guilds/{id}/invites` | oui | membre : ses invitations ; `MANAGE_GUILD` : toutes |
| POST | `/guilds/{id}/invites` | oui | membre |
| DELETE | `/guilds/{id}/invites/{code}` | oui | auteur de l’invitation ou `MANAGE_GUILD` |
| POST | `/invites/{code}` | oui | |
| POST | `/uploads` | oui | auteur du message, `ATTACH_FILES` dans le salon |
| GET | `/attachments/{id}` | oui | membre |
| POST | `/voice/join` | oui | `CONNECT` dans le salon |
| POST | `/voice/leave` | oui | |
| GET | `/metrics` | non | |
| GET | `/health` | non | |

Mots de passe : Argon2id.

## Identifiants

Les identifiants sont des snowflakes de 64 bits (`rcord-proto::ids`). Dans tout le JSON du protocole, REST comme gateway, ils sont écrits en **chaînes décimales** : `"id": "114677123456789012"`. Ils dépassent 2^53 et ne tiennent donc pas dans un `Number` JavaScript ; un client les garde tels quels, en chaînes.

- Le serveur émet toujours des chaînes : champs `id`, `guild_id`, `channel_id`, `user_id`, `owner_id`, `author_id`, `message_id`, `role_id`, `parent_id`, `reply_to`, `inviter_id`, `target_id`, `dm_id`, et listes `role_ids`, `recipient_ids`, `participants`.
- En entrée, un identifiant est accepté en chaîne décimale (1 à 20 chiffres, sans signe ni espace) ou en entier JSON non signé. Toute autre valeur rend le corps illisible pour la route : 422.
- Dans une URL ou un paramètre de requête (`before`, `channel_id`), l’identifiant s’écrit en chiffres.
- Restent des nombres : les masques de permissions (`permissions`, `allow`, `deny`), `position`, `color`, les compteurs, `ssrc`, et les dates des invitations (secondes Unix).

## Codes de réponse

| Code HTTP | Cas |
| --- | --- |
| 400 | entrée invalide |
| 422 | corps JSON bien formé mais illisible pour la route : champ obligatoire absent, type inattendu, identifiant mal écrit |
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
- `POST /guilds`, `POST /invites/{code}` et `POST /guilds/{id}/channels` émettent aussi `GUILD_CREATE` (pour l’appelant) ou `CHANNEL_CREATE` (pour la guilde) sur le gateway. `POST /invites/{code}` émet en plus `GUILD_MEMBER_ADD` vers la guilde quand l’appelant n’en était pas déjà membre.

## Serveurs

Une guilde est `{ id, name, owner_id, icon_url }`. `icon_url` vaut `null` tant qu’aucune icône n’est définie.

- `POST /guilds` avec `{ "name" }` crée dans une seule transaction la guilde, l’appartenance de son propriétaire, son rôle « tout le monde » et deux salons : `general` (texte, position 0) et `General` (vocal, position 1).
- `PATCH /guilds/{id}` avec `{ "name", "icon_url" }` : seuls les champs présents changent, au moins un est requis. `icon_url` est une URL `http` ou `https` de 512 caractères au plus ; `null` ou une chaîne vide retire l’icône. Renvoie la guilde et émet `GUILD_UPDATE`.
- `PUT /guilds/{id}/owner` avec `{ "user_id" }` transmet la propriété à un autre membre : 400 pour soi-même, 404 si la cible n’est pas membre, 403 si l’appelant n’est pas le propriétaire. L’ancien propriétaire redevient un membre ordinaire. Renvoie la guilde et émet `GUILD_UPDATE`.
- `DELETE /guilds/{id}` supprime la guilde avec ses salons, messages, pièces jointes, rôles, réglages de salon et invitations ; l’index de recherche est nettoyé et les fichiers joints sont retirés du disque. Les états vocaux de la guilde sont retirés. Émet `GUILD_DELETE` vers tous les membres.
- `DELETE /guilds/{id}/members/me` fait quitter la guilde à l’appelant : ses rôles et ses réglages de salon personnels sont supprimés, son état vocal dans la guilde aussi ; ses messages restent. Le propriétaire reçoit 400 : il doit d’abord transmettre la propriété ou supprimer la guilde. Émet `GUILD_DELETE` vers l’appelant et `GUILD_MEMBER_REMOVE` vers la guilde.

## Salons

Un salon est `{ id, guild_id, name, kind, parent_id, position }`, `kind` valant `text`, `voice` ou `category`. `GET /guilds/{id}/channels` les renvoie triés par `position` puis par `id`.

- `POST /guilds/{id}/channels` avec `{ "name", "kind", "parent_id" }` place le salon après tous les autres (`position` = plus grande position de la guilde + 1). `parent_id`, facultatif, désigne une catégorie de la même guilde ; une catégorie n’a jamais de parent (400).
- `PATCH /channels/{id}` avec `{ "name", "position", "parent_id" }` : seuls les champs présents changent, au moins un est requis. `position` va de 0 à 10 000. `parent_id: null` sort le salon de sa catégorie. Renvoie le salon et émet `CHANNEL_UPDATE` s’il a changé.
- `PATCH /guilds/{id}/channels` avec `[{ "id", "position", "parent_id" }]` réordonne de 1 à 200 salons en une transaction ; `parent_id` est facultatif (absent : inchangé, `null` : hors catégorie). Un salon cité deux fois ou une position hors bornes répond 400, un salon inconnu de la guilde 404, et rien n’est alors appliqué. Renvoie la liste complète des salons et émet `CHANNEL_UPDATE` pour chaque salon réellement déplacé.
- `DELETE /channels/{id}` supprime le salon avec ses messages, ses pièces jointes et ses réglages ; l’index de recherche est nettoyé. Supprimer une catégorie conserve ses salons, qui repassent à `parent_id: null`. Les membres présents dans un salon vocal supprimé en sont retirés (`VOICE_STATE_UPDATE`). Émet `CHANNEL_DELETE`.

Deux salons peuvent porter la même `position` : l’ordre se départage alors par `id`. L’interface réécrit des positions consécutives pour le groupe qu’elle réordonne (salons d’une même catégorie, salons hors catégorie, ou catégories entre elles).

## Invitations

- `POST /guilds/{id}/invites` : voir « Entrées ». Renvoie `{ code, guild_id }`.
- `GET /guilds/{id}/invites` renvoie les invitations encore utilisables (ni expirées, ni épuisées), de la plus récente à la plus ancienne : `{ code, guild_id, inviter_id, max_uses, uses, expires_at, created_at }`, les deux dates en secondes Unix, `max_uses` et `expires_at` à `null` quand il n’y a pas de limite. Un membre sans `MANAGE_GUILD` ne voit que les siennes.
- `DELETE /guilds/{id}/invites/{code}` révoque une invitation de la guilde, utilisable ou non : 404 pour un code inconnu, 403 pour l’invitation d’un autre sans `MANAGE_GUILD`. Le code cesse aussitôt de fonctionner.

## Profils

Un utilisateur est `{ id, username, display_name, avatar_url, banner_url, bio, custom_status }`. `POST /auth/login`, `GET /users/me`, `GET /users/{id}`, `GET /guilds/{id}/members` et les listes d’amis ou de destinataires renvoient cette forme.

`PATCH /users/me` ne modifie que les champs présents dans le corps ; `null` ou une chaîne vide efface le champ. `display_name` : 32 caractères au plus. `bio` : 190 caractères au plus, retours à la ligne admis. `custom_status` : 128 caractères au plus, sur une ligne. `avatar_url` et `banner_url` : URL `http` ou `https` de 512 caractères au plus. Une valeur hors limites répond 400. Chaque modification émet `USER_UPDATE` vers l’utilisateur, les membres de ses guildes et ses amis.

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

Un rôle est `{ id, guild_id, name, permissions, position, color, hoist }` : `color` est un entier RGB (0 à 16777215), `hoist` demande l’affichage séparé des membres, `position` va de 0 à 1000 et `permissions` est le masque de `rcord-proto::Permissions`.

Le rôle « tout le monde » : chaque guilde possède un rôle de base, ligne réelle de la table `roles`, créé avec la guilde (et par la migration `0008` pour les guildes plus anciennes). Son identifiant est celui de la guilde, son nom `@everyone`, sa position 0. Tous les membres le détiennent sans qu’il leur soit attribué : il n’apparaît pas dans `member-roles`. Ses permissions sont le point de départ de chaque membre ; à la création elles valent `VIEW_CHANNEL`, `SEND_MESSAGES`, `CONNECT`, `SPEAK`, `ATTACH_FILES` et `ADD_REACTIONS`, et elles se modifient comme celles d’un autre rôle.

- `GET /guilds/{id}/roles` renvoie les rôles par position décroissante, le rôle « tout le monde » en dernier.
- `POST /guilds/{id}/roles` et `PATCH …/roles/{role_id}` prennent `{ name, color, hoist, position, permissions }` ; à la modification, les champs absents sont conservés. 250 rôles au plus par guilde, rôle « tout le monde » compris. Émettent `GUILD_ROLE_CREATE` et `GUILD_ROLE_UPDATE`.
- Rôle « tout le monde » : seul `permissions` se modifie (un autre champ changé répond 400) ; il ne peut être ni supprimé, ni attribué, ni retiré (400).
- `DELETE …/roles/{role_id}` supprime le rôle, ses attributions et ses réglages de salon, et émet `GUILD_ROLE_DELETE`.
- Hiérarchie : en dehors du propriétaire, on ne crée, modifie, supprime ou attribue que des rôles de position strictement inférieure à celle de son rôle le plus haut, et on n’accorde que des permissions que l’on détient (403 sinon). Le rôle « tout le monde » est en position 0 : il faut un rôle de position 1 ou plus pour en changer les permissions.
- `GET /guilds/{id}/member-roles` renvoie `[{ user_id, role_ids }]` ; `PUT` et `DELETE …/members/{user_id}/roles/{role_id}` attribuent ou retirent un rôle et émettent `GUILD_MEMBER_UPDATE` quand la liste change.
- `PUT /channels/{id}/overwrites/{target_id}` avec `{ "target_kind": "role" | "member", "allow", "deny" }`. `target_id` est un rôle de la guilde — le rôle « tout le monde » compris, donc l’identifiant de la guilde pour viser tous les membres — ou un membre ; une cible inconnue répond 404. `allow` et `deny` sont disjoints et limités aux permissions de salon (`ADMINISTRATOR`, `MANAGE_GUILD`, `MANAGE_CHANNELS`, `KICK_MEMBERS` et `BAN_MEMBERS` sont refusées) ; deux masques vides suppriment le réglage. Émet `CHANNEL_OVERWRITE_UPDATE`, ou `CHANNEL_OVERWRITE_DELETE` quand le réglage disparaît ; `DELETE` émet `CHANNEL_OVERWRITE_DELETE`.
- Permissions effectives dans un salon : celles de la guilde, c’est-à-dire les permissions du rôle « tout le monde » réunies à celles des rôles du membre (propriétaire et `ADMINISTRATOR` : toutes, sans réglage possible), puis le réglage de salon du rôle « tout le monde », puis l’union des réglages des autres rôles du membre, puis son réglage personnel ; à chaque étape `deny` est retiré avant d’ajouter `allow`. Sans `VIEW_CHANNEL`, aucune permission n’est accordée. `GET /channels/{id}/permissions` renvoie `{ channel_id, permissions }` pour l’appelant.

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
| `DELETE /guilds/{id}/invites/{code}` | 60 par minute | utilisateur |
| `POST /invites/{code}` | 20 par minute | utilisateur |
| modifier, transférer, supprimer, quitter une guilde | 30 par minute | utilisateur |
| `POST /dms/{id}/messages` | compteur partagé avec les messages de salon | utilisateur |
| `POST /dms` | 30 par 10 minutes | utilisateur |
| `POST /friends` | 20 par 10 minutes | utilisateur |
| autres changements de relation | 60 par minute | utilisateur |
| `PATCH /users/me` | 10 par minute | utilisateur |
| réactions | 40 par 10 secondes | utilisateur |
| épingles | 30 par minute | utilisateur |
| rôles, réglages de salon, création, modification, réordonnancement et suppression de salons | 60 par minute, compteur commun | utilisateur |
| `GET /guilds/{id}/search` | 30 par 10 secondes | utilisateur |
