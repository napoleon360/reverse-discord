# Activités et applications embarquées (J52)

Référence stable du socle des Activités : sessions multijoueurs en temps réel, catalogue, carte d’invitation et pont des applications embarquées. Les jalons J53a à J53c, J54, J75 et J77 s’appuient sur ce document. Les choix d’architecture sont en section 8 d’`ETAT_PROJET.md`, la parité avec Discord dans `docs/parite/activites.md`.

Identifiants en chaîne décimale, corps en JSON, refus au format habituel `{ code, message }`. Les événements d’activité ne sont jamais envoyés aux robots.

## 1. Session

Une session vit en mémoire dans `rcord-server` : elle disparaît au redémarrage du serveur (les clients reçoivent alors un `READY` sans session et ferment leur scène).

```json
{
  "session_id": "123077142098481200",
  "activity_id": "rcord:whiteboard",
  "name": "Tableau blanc",
  "channel_id": "123077142098481153",
  "guild_id": "123077142098481152",
  "host_id": "123077000000000001",
  "state": "lobby",
  "participants": [
    { "user_id": "123077000000000001", "role": "player", "ready": false, "connected": true, "joined_at": 1796569000000 }
  ],
  "max_players": 25,
  "settings": {},
  "shared_state": {},
  "seq": 1,
  "created_at": 1796569000000
}
```

| Champ | Sens |
| --- | --- |
| `activity_id` | `rcord:<nom>` pour une activité native, `app:<application_id>` pour une application embarquée approuvée |
| `channel_id` | salon texte, salon vocal (ou scène), MP ou groupe ; `guild_id` absent hors serveur |
| `state` | `lobby`, `playing` ou `finished` ; seul l’hôte le change |
| `participants[].role` | `player` (compte dans `max_players`, peut agir) ou `spectator` (reçoit tout, n’agit pas) |
| `participants[].connected` | faux pendant la grâce de reconnexion |
| `settings` | objet JSON libre de l’activité, 4 Kio au plus, écrit par l’hôte |
| `shared_state` | état partagé publié par l’hôte : 256 clés au plus (`[A-Za-z0-9_.:-]`, 64 caractères), 64 Kio en tout |
| `seq` | compteur monotone de la session : chaque changement, action ou patch l’augmente de 1 |

Le résumé de salon (`ActivitySummary`) ne porte que `session_id`, `activity_id`, `name`, `channel_id`, `guild_id`, `host_id`, `state`, `players`, `spectators` et `max_players`.

### Limites

| Limite | Valeur |
| --- | --- |
| Joueurs par session | 1 à 25 (8 par défaut pour une application), plafonné par l’activité |
| Spectateurs par session | 50 |
| Sessions par salon | 4 ; une seule par salon vocal |
| Sessions tenues par un même hôte | 3 |
| Sessions suivies par une même personne | 8 |
| Actions et patchs par participant | 20 par seconde, 16 Kio par message |
| Grâce de reconnexion | 30 s |
| Inactivité avant fermeture | 6 h |

### Droits

- Lancer ou rejoindre dans un serveur : `VIEW_CHANNEL` et `SEND_MESSAGES` (salon texte) ou `CONNECT` (salon vocal), puis `require_participation` (exclusion temporaire, vérification, accueil).
- Salon vocal : il faut y être connecté ; une seule activité à la fois. Lancer par-dessus une activité en cours rend `40115` ; l’hôte de l’activité en cours ou un modérateur `MANAGE_CHANNELS` la remplace avec `replace: true`.
- MP et groupe : être membre de la conversation, sans blocage avec l’autre personne dans un MP. Pas d’activité dans une conversation secrète (son état traverserait le serveur en clair). Le client ne propose pas non plus d’activité dans les notes personnelles ni dans une conversation avec un robot.
- Fermer la session : l’hôte ou un modérateur `MANAGE_CHANNELS`.

### Éviction et hôte

- Une personne expulsée, bannie, exclue temporairement, qui perd `VIEW_CHANNEL`, qui quitte le serveur ou le groupe, qui est bloquée (MP) ou qui quitte le salon vocal d’une session vocale est retirée aussitôt : elle reçoit `ACTIVITY_SESSION_DELETE` (`reason: "removed"`), les autres `ACTIVITY_SESSION_UPDATE`.
- Un participant dont la dernière connexion gateway tombe passe `connected: false`. S’il revient dans les 30 s (`RESUME` ou nouvelle connexion), il retrouve sa place ; sinon il est retiré.
- Si l’hôte part ou se déconnecte, le plus ancien joueur connecté devient hôte aussitôt (à défaut, le plus ancien spectateur connecté). Si personne d’autre n’est connecté, l’hôte garde son rôle pendant la grâce ; à son terme les places perdues sont retirées et la session, vide, se ferme (`host_left` si l’hôte en était le dernier membre, `empty` sinon).
- Un salon, un serveur ou une conversation supprimés ferment leurs sessions (`channel_closed`). Une application révoquée ferme les siennes (`revoked`).

## 2. REST

Toutes les routes exigent une session utilisateur, sauf l’échange de code (jeton de robot).

| Route | Effet |
| --- | --- |
| `GET /api/v1/activities/catalog` | `{ activities: [ActivityCatalogEntry] }` : activités natives, puis applications approuvées |
| `GET /api/v1/activities/active` | `{ sessions: [ActivitySession], channels: [ActivitySummary] }` : mes sessions et les résumés des salons que je vois |
| `POST /api/v1/channels/{channel_id}/activities` | lance une session dans un salon de serveur |
| `POST /api/v1/dms/{dm_id}/activities` | lance une session dans un MP ou un groupe |
| `GET /api/v1/activities/{session_id}` | `{ session: ActivitySummary \| null, joined }` : état d’une carte d’invitation ; `session` vaut `null` pour une session close comme pour un salon que l’appelant ne voit pas |
| `POST /api/v1/activities/{session_id}/join` | `{ role, ready? }` → `ActivitySession` ; sert aussi à changer de rôle ou de drapeau `ready` |
| `POST /api/v1/activities/{session_id}/leave` | 204 |
| `PATCH /api/v1/activities/{session_id}/settings` | hôte : `{ settings?, max_players?, state?, host_id? }` → `ActivitySession` |
| `POST /api/v1/activities/{session_id}/invite` | participant : reposte la carte dans le salon → `{ session, message_id }` ; 403 si le message ne peut pas être posté ; 4 par minute |
| `DELETE /api/v1/activities/{session_id}` | hôte ou modérateur : 204 |
| `POST /api/v1/activities/{session_id}/authorize` | participant d’une session `app:*` : `{ code, expires_in }` |
| `POST /api/v1/activities/codes/exchange` | jeton de robot de l’application : `{ code }` → `ActivityIdentity` |
| `PATCH /api/v1/applications/{application_id}/activity` | propriétaire : `{ entry_url?, description?, max_players?, enabled? }` → `Application` |
| `GET /api/v1/admin/activity-apps` | administrateur : `{ applications: [AdminActivityApp], frame_origins: [string] }` |
| `PUT /api/v1/admin/activity-apps/{application_id}` | administrateur, fenêtre sudo : `{ approved }` → la liste à jour, comme le `GET` |

### Catalogue

```json
{
  "activity_id": "app:123077142186561536",
  "name": "Quiz Test",
  "description": "Un quiz pour essayer le pont embarqué.",
  "kind": "application",
  "launch": "session",
  "min_players": 1,
  "max_players": 8,
  "voice_only": false,
  "spectators": true,
  "single_per_channel": false,
  "application_id": "123077142186561536",
  "entry_url": "https://example.org/rcord-activity/",
  "origin": "https://example.org",
  "icon_url": null
}
```

`kind` : `game`, `collaborative` ou `application`. `launch` : `session` (lancée par `POST …/activities`) ou `panel` (ouverte par son propre panneau ; `rcord:watch`, réservée au vocal, en est une et refuse le lancement par session). `duration_minutes` est présent quand l’activité annonce une durée.

Activités natives de J52 : `rcord:whiteboard` (session ; un spectateur ne dessine pas) et `rcord:watch` (panneau Watch Together). J53a à J53c ajoutent les leurs à `native_catalog()` de `rcord-proto`.

### Lancement

`POST /channels/{channel_id}/activities` et `POST /dms/{dm_id}/activities` : `{ activity_id, settings?, max_players?, replace? }` → `{ session, message_id }`. Le serveur crée la session, y place l’appelant comme hôte et joueur, puis poste au nom de l’hôte un message ordinaire dont le contenu est `rcord://activity/<session_id>` : c’est la carte d’invitation. Si le message ne peut pas être posté (ralenti, AutoMod), la session existe quand même et `message_id` vaut `null`.

### Codes de refus

| Code | Sens |
| --- | --- |
| `40115` | une activité occupe déjà ce salon vocal (relancer avec `replace: true` si l’on en a le droit) |
| `40116` | plus de place de joueur (ou de spectateur) |
| `40117` | il faut être dans le salon vocal de l’activité |
| `40118` | activité inconnue, désactivée, non approuvée ou révoquée |
| `40119` | adresse d’entrée refusée |
| `40120` | trop de sessions ouvertes (salon, hôte ou personne) |
| `40121` | code d’échange inconnu, expiré, déjà utilisé ou émis pour une autre application |

Les 400 couvrent les corps invalides, les 403 l’absence de droit (hôte, modérateur, propriétaire), les 404 une session close ou un salon invisible, les 429 les limites de débit des routes.

## 3. Gateway

### Événements (serveur vers client)

| Événement | Destinataires | Données |
| --- | --- | --- |
| `ACTIVITY_SESSION_CREATE` | la personne qui entre dans la session | `ActivitySession` |
| `ACTIVITY_SESSION_UPDATE` | les participants | `ActivitySession` (participants, hôte, état, réglages) |
| `ACTIVITY_SESSION_DELETE` | la personne qui sort, ou tous à la fermeture | `{ session_id, channel_id, guild_id?, reason }` |
| `ACTIVITY_ACTION` | les participants, émetteur compris | `{ session_id, user_id, seq, payload }` |
| `ACTIVITY_STATE_PATCH` | les participants, émetteur compris | `{ session_id, user_id, seq, set, unset }` |
| `ACTIVITY_REJECTED` | l’émetteur seul | `{ session_id, reason }` |
| `ACTIVITY_CHANNEL_UPDATE` | tous ceux qui voient le salon | `{ channel_id, guild_id?, sessions: [ActivitySummary] }` |

`reason` d’un `ACTIVITY_SESSION_DELETE` : `left`, `removed`, `closed`, `empty`, `host_left`, `replaced`, `idle`, `revoked`, `channel_closed`.

`reason` d’un `ACTIVITY_REJECTED` : `invalid`, `unknown_session`, `not_participant`, `spectator`, `not_host`, `rate_limited`, `payload_too_large`, `state_full`.

Seul `ACTIVITY_CHANNEL_UPDATE` sort de la session : il ne porte que des compteurs, pour le badge « Activité en cours » et la carte d’invitation. Aucune action, aucun état partagé ni la liste des participants ne sont envoyés hors de la session.

### Opcodes (client vers serveur)

| Opcode | Nom | Données |
| --- | --- | --- |
| 15 | `ACTIVITY_ACTION` | `{ session_id, payload }` : joueurs seulement ; relayé tel quel, le serveur n’interprète pas `payload` |
| 16 | `ACTIVITY_STATE_PATCH` | `{ session_id, set, unset }` : hôte seulement ; le serveur applique `unset` puis `set` à `shared_state` |

Chaque participant a un seau de 20 messages par seconde, commun aux deux opcodes ; un message de plus de 16 Kio est refusé. Un refus ne ferme pas la connexion : l’émetteur reçoit `ACTIVITY_REJECTED`.

### Reconnexion

- `RESUME` réussi : le serveur renvoie les événements manqués, puis un `ACTIVITY_SESSION_UPDATE` par session dont la personne est encore membre : c’est le snapshot courant, `seq` compris. Une session quittée ou close pendant la coupure a déjà produit son `ACTIVITY_SESSION_DELETE`.
- Nouvelle connexion (`IDENTIFY`) : le client relit `GET /activities/active`.
- Le client ignore un snapshot ou un patch dont le `seq` n’est pas supérieur à celui qu’il tient déjà.

## 4. Applications embarquées

### Déclaration et approbation

La migration `0051` ajoute à `applications` : `activity_entry_url`, `activity_description`, `activity_max_players`, `activity_enabled` (faux par défaut), `activity_approval` (`none`, `pending`, `approved`, `rejected`), `activity_origin` et `activity_reviewed_at`.

L’adresse d’entrée est refusée (`40119`) si elle n’est pas en `https://`, si elle porte des identifiants `user:pass@`, un fragment `#` (réservé au jeton du pont) ou un port, si son hôte est une adresse IP ou un nom privé (`localhost`, `.local`, `.internal`, `.lan`, `.home`, `.corp`, `.intranet`, `.home.arpa`, `.onion`, `.invalid`, nom sans point), ou si le nom ne se résout pas, ou se résout vers une adresse non publique (privée, boucle locale, lien local, métadonnées d’hébergeur : le même filtre que les aperçus de liens). La résolution est refaite à l’approbation.

Activer l’activité ou changer son adresse remet `activity_approval` à `pending`. L’administrateur approuve ou révoque (`PUT /admin/activity-apps/{id}`, fenêtre sudo ; l’auteur et la date de la décision sont enregistrés avec l’application). Tant que l’application n’est pas `approved` et `enabled`, elle est absente du catalogue, impossible à lancer (`40118`) et son origine n’est pas dans la CSP. Une révocation ferme ses sessions en cours.

### CSP

- Web : `rcord-server` sert l’interface avec `frame-src https://www.youtube-nocookie.com` suivi des origines `https://` exactes des applications approuvées (32 au plus), recalculées à chaque approbation, révocation, changement d’adresse ou suppression d’application. Une page déjà ouverte garde l’ancienne politique : le client le détecte (`securitypolicyviolation`) et propose de recharger rcord.
- Bureau (`rcord.exe`) : CSP figée à la compilation, sans origine tierce. Les applications embarquées sont réservées au client web ; les activités natives marchent partout.

### Montage

Le client relit le catalogue au montage et n’insère l’iframe que si l’activité y figure avec une adresse `https://` dont l’origine égale l’origine annoncée. L’iframe porte `sandbox="allow-scripts allow-forms allow-pointer-lock"`, `allow="autoplay"`, `referrerpolicy="no-referrer"` et l’adresse `entry_url#rcord_token=<64 hex>` : 32 octets de `crypto.getRandomValues`, tirés à chaque montage.

### Pont `postMessage`

L’iframe a l’origine opaque `"null"` : l’hôte ne vérifie pas l’origine. Il accepte un message seulement si `event.source === iframe.contentWindow` **et** si le jeton est exact (comparaison à temps constant). Tout le reste (jeton absent ou faux, autre fenêtre, schéma invalide, plus de 32 Kio, plus de 60 messages par seconde) est ignoré sans réponse.

Application vers hôte :

```json
{ "rcord": 1, "token": "<64 hex>", "id": 7, "type": "sendAction", "payload": { "kind": "move" } }
```

| `type` | `payload` | Résultat |
| --- | --- | --- |
| `ready` | aucun | contexte ; obligatoire avant tout autre message (`not_ready` sinon) |
| `getContext` | aucun | contexte |
| `sendAction` | JSON, 16 Kio au plus | `null` ; l’action part par l’opcode 15 |
| `setReady` | `{ ready: boolean }` | `null` |
| `requestLeave` | aucun | `null` ; la scène se ferme |
| `authorize` | aucun | `{ code, expires_in }` après accord de la personne |

Hôte vers application (envoyé avec la cible `"*"`, puisque l’origine est opaque ; l’hôte ne renvoie jamais le jeton) :

```json
{ "rcord": 1, "type": "response", "id": 7, "ok": true, "result": null }
{ "rcord": 1, "type": "response", "id": 8, "ok": false, "error": { "code": "refused", "message": "…" } }
{ "rcord": 1, "type": "event", "event": "action", "data": { "user_id": "…", "seq": 12, "payload": { "kind": "move" } } }
```

Événements : `context`, `action`, `state`, `rejected`, `layout`, `closed`. Le contexte est une liste blanche : session, salon courant (identifiant, nom, type, serveur), participants (identifiant, pseudo, nom affiché, avatar, rôle, `ready`, `connected`, `host`), état, réglages, état partagé, langue, thème et disposition. Il ne contient jamais le jeton rcord, de cookie, d’autre salon, serveur ou MP, d’adresse électronique ni de clé E2EE. `avatar_url` y est une adresse absolue vers l’instance (les avatars sont publics), puisque l’iframe résout les chemins contre sa propre origine.

Un rechargement de l’iframe remet la poignée de main à zéro : l’application doit renvoyer `ready`.

### Code d’échange

`authorize` rend un code de 256 bits, valable 60 s, à usage unique, lié à la personne, à la session et à l’application (8 codes vivants par personne). Le serveur de l’application l’échange par `POST /activities/codes/exchange` avec son jeton de robot et reçoit :

```json
{
  "user": { "id": "…", "username": "bob", "display_name": null, "avatar_url": null },
  "session_id": "…",
  "activity_id": "app:…",
  "channel_id": "…",
  "guild_id": "…",
  "role": "player",
  "host": false,
  "issued_at": 1796569000000
}
```

C’est une assertion d’identité, pas un jeton d’accès ; `avatar_url` y est un chemin relatif à l’instance. Vingt échecs d’échange par minute bloquent l’application pour la fenêtre.

## 5. SDK

`sdk/embedded-app/` (TypeScript strict, aucune dépendance) : `connect()`, `ready()`, `getContext()`, `sendAction(payload)`, `onEvent(cb)`, `setReady()`, `requestLeave()`, `authorize()`. Voir `sdk/embedded-app/README.md`.
