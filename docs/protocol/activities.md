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
- Si l’hôte part volontairement (départ de la session, ou sortie du salon vocal alors qu’il est toujours en ligne), le plus ancien joueur connecté devient hôte aussitôt (à défaut, le plus ancien spectateur connecté). S’il se déconnecte, il garde `host_id` pendant toute la grâce de 30 s : un F5 ou un `RESUME` dans ce délai lui rend sa place d’hôte intacte, et personne ne peut se l’attribuer entre-temps. À l’expiration de la grâce, sa place est retirée et l’hôte passe au plus ancien joueur connecté ; si personne d’autre n’est assis, la session, vide, se ferme (`host_left` si l’hôte en était le dernier membre, `empty` sinon) (J55-HS-b).
- Un salon, un serveur ou une conversation supprimés ferment leurs sessions (`channel_closed`). Une application révoquée ferme les siennes (`revoked`).

## 2. REST

Toutes les routes exigent une session utilisateur, sauf l’échange de code (jeton de robot).

| Route | Effet |
| --- | --- |
| `GET /api/v1/activities/catalog` | `{ activities: [ActivityCatalogEntry] }` : activités natives, puis applications approuvées |
| `GET /api/v1/activities/active` | `{ sessions: [ActivitySession], channels: [ActivitySummary], games? }` : mes sessions, les résumés des salons que je vois et, pour chaque jeu natif dont je suis participant, son état vu par moi (`[ActivityGameState]`, section 6) |
| `GET /api/v1/activities/results/{result_id}` | `{ result: GameResult \| null, live }` : fiche de score d’un jeu natif ; `result` vaut `null` pour une fiche inconnue comme pour un salon que l’appelant ne voit pas ; `live` dit si la session existe encore |
| `PUT /api/v1/activities/{session_id}/quiz` | hôte d’une session `rcord:trivia`, au salon de partie : corps JSON brut (256 Kio au plus) → `{ title, count }` ; 400 avec `message` = code de problème, suivi de `@N` pour la question N (`json`, `schema`, `count`, `choices`, `duplicate_choice`, `answer`, `html`, `control`, `empty`, `too_long`, `utf8`, `too_large`) ; 403 hors hôte ; 404 pour un autre jeu ou une session invisible ; 413 au-delà de 256 Kio ; `40122` pendant une partie. Le quiz vit dans la mémoire de la session, jamais sur disque |
| `GET /api/v1/activities/{session_id}/pgn` | partie d’échecs : `{ pgn }`, la dernière manche jouée ou en cours ; 404 pour un autre jeu, une session close, un salon invisible ou une table sans manche |
| `POST /api/v1/channels/{channel_id}/activities` | lance une session dans un salon de serveur |
| `POST /api/v1/dms/{dm_id}/activities` | lance une session dans un MP ou un groupe |
| `GET /api/v1/activities/{session_id}` | `{ session: ActivitySummary \| null, joined }` : état d’une carte d’invitation ; `session` vaut `null` pour une session close comme pour un salon que l’appelant ne voit pas |
| `POST /api/v1/activities/{session_id}/join` | `{ role, ready? }` → `ActivitySession` ; sert aussi à changer de rôle ou de drapeau `ready` |
| `POST /api/v1/activities/{session_id}/leave` | 204 |
| `PATCH /api/v1/activities/{session_id}/settings` | hôte : `{ settings?, max_players?, state?, host_id? }` → `ActivitySession` |
| `POST /api/v1/activities/{session_id}/invite` | participant : reposte la carte dans le salon → `{ session, message_id }` ; 403 si le message ne peut pas être posté ; 4 par minute |
| `DELETE /api/v1/activities/{session_id}` | hôte ou modérateur : 204 |
| `POST /api/v1/activities/{session_id}/authorize` | participant d’une session `app:*`, corps facultatif `{ shown: { name, entry_url } }` : `{ code, expires_in }` ; 403 `40183` si l’application ne porte plus ce nom ou cette adresse |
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
| `40122` | jeu natif : passer en spectateur pendant une manche où l’on joue, ou changer `settings`, `max_players` ou `state` par `PATCH …/settings` (les options d’un jeu se règlent dans son salon de partie, section 6) |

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
| `ACTIVITY_REJECTED` | l’émetteur seul | `{ session_id, reason, error? }` ; `error` n’accompagne que `reason: "game"` |
| `ACTIVITY_GAME_STATE` | chaque participant d’un jeu natif, avec sa propre vue | `ActivityGameState` : `{ session_id, rev, game }` (section 6) |
| `ACTIVITY_CHANNEL_UPDATE` | tous ceux qui voient le salon | `{ channel_id, guild_id?, sessions: [ActivitySummary] }` |

`reason` d’un `ACTIVITY_SESSION_DELETE` : `left`, `removed`, `closed`, `empty`, `host_left`, `replaced`, `idle`, `revoked`, `channel_closed`.

`reason` d’un `ACTIVITY_REJECTED` : `invalid`, `unknown_session`, `not_participant`, `spectator`, `not_host`, `rate_limited`, `payload_too_large`, `state_full`, `game` (action refusée par le moteur d’un jeu natif, cause dans `error`, ou opcode 16 envoyé à un jeu natif).

Seul `ACTIVITY_CHANNEL_UPDATE` sort de la session : il ne porte que des compteurs, pour le badge « Activité en cours » et la carte d’invitation. Aucune action, aucun état partagé ni la liste des participants ne sont envoyés hors de la session.

### Opcodes (client vers serveur)

| Opcode | Nom | Données |
| --- | --- | --- |
| 15 | `ACTIVITY_ACTION` | `{ session_id, payload }` : joueurs seulement ; relayé tel quel, le serveur n’interprète pas `payload`. Pour un jeu natif (section 6), `payload` est une action du moteur : le serveur l’applique et répond par `ACTIVITY_GAME_STATE`, jamais par un relais |
| 16 | `ACTIVITY_STATE_PATCH` | `{ session_id, set, unset }` : hôte seulement ; le serveur applique `unset` puis `set` à `shared_state` |

Chaque participant a un seau de 20 messages par seconde, commun aux deux opcodes ; un message de plus de 16 Kio est refusé. Un refus ne ferme pas la connexion : l’émetteur reçoit `ACTIVITY_REJECTED`.

### Reconnexion

- `RESUME` réussi : le serveur renvoie les événements manqués, puis un `ACTIVITY_SESSION_UPDATE` par session dont la personne est encore membre : c’est le snapshot courant, `seq` compris, puis un `ACTIVITY_GAME_STATE` complet (journal depuis le début de la manche) par jeu natif. Une session quittée ou close pendant la coupure a déjà produit son `ACTIVITY_SESSION_DELETE`.
- Nouvelle connexion (`IDENTIFY`) : le client relit `GET /activities/active`.
- Le client ignore un snapshot ou un patch dont le `seq` n’est pas supérieur à celui qu’il tient déjà.

## 4. Applications embarquées

### Déclaration et approbation

La migration `0051` ajoute à `applications` : `activity_entry_url`, `activity_description`, `activity_max_players`, `activity_enabled` (faux par défaut), `activity_approval` (`none`, `pending`, `approved`, `rejected`), `activity_origin` et `activity_reviewed_at`.

L’adresse d’entrée est refusée (`40119`) si elle n’est pas en `https://`, si elle porte des identifiants `user:pass@`, un fragment `#` (réservé au jeton du pont) ou un port, si son hôte est une adresse IP ou un nom privé (`localhost`, `.local`, `.internal`, `.lan`, `.home`, `.corp`, `.intranet`, `.home.arpa`, `.onion`, `.invalid`, nom sans point), ou si le nom ne se résout pas, ou se résout vers une adresse non publique (privée, boucle locale, lien local, métadonnées d’hébergeur : le même filtre que les aperçus de liens). La résolution est refaite à l’approbation.

Activer l’activité ou changer son adresse remet `activity_approval` à `pending`. L’administrateur approuve ou révoque (`PUT /admin/activity-apps/{id}`, fenêtre sudo ; l’auteur et la date de la décision sont enregistrés avec l’application). Tant que l’application n’est pas `approved` et `enabled`, elle est absente du catalogue, impossible à lancer (`40118`) et son origine n’est pas dans la CSP. Une révocation ferme ses sessions en cours.

### CSP

- Web : `rcord-server` sert l’interface avec `frame-src https://www.youtube-nocookie.com 'self'` (le `'self'` sert au seul bac à sable des plugins JavaScript, J59-HS-b) suivi des origines `https://` exactes des applications approuvées (32 au plus), recalculées à chaque approbation, révocation, changement d’adresse ou suppression d’application. Une page déjà ouverte garde l’ancienne politique : le client le détecte (`securitypolicyviolation`) et propose de recharger rcord.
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

## 6. Jeux natifs à serveur arbitre (J53a)

`rcord:connect4` (Puissance 4) et `rcord:chess` (Échecs) sont des sessions ordinaires (lancement, carte d’invitation, rôles, éviction, grâce de 30 s) dont l’état ne vient d’aucun client : un moteur en mémoire (`crates/rcord-server/src/activities/games/`) valide chaque action, tient les pendules et produit pour chaque participant sa propre vue. Deux places de joueur, spectateurs admis ; dans un salon vocal, une seule activité à la fois, comme pour toute activité.

### Moteur

- Trait `GameEngine` : `apply(user_id, action, table)` (action d’un joueur), `state_for(viewer, table)` (vue d’une personne : seule source de ce qu’elle voit) et `tick(table)` (toutes les 100 ms : pendules, minuteurs, inactivité, manche suivante). `Duel<R>` porte ce qui est commun aux duels (salon de partie, options, séries, abandon, revanche, score) ; `R` porte les règles d’un jeu.
- Horloges monotones (`Instant`) ; `server_now` (ms depuis l’époque) accompagne chaque vue pour l’affichage. Les durées restantes sont données en millisecondes au moment de l’envoi ; le client décompte à partir de la réception.
- Une vue ne contient que ce que la personne a le droit de voir : les coups anticipés d’un joueur ne figurent que dans sa vue à lui (`board.premoves`), jamais dans celle de l’adversaire ni d’un spectateur.
- Même seau que les autres actions (20 par seconde et par participant, 16 Kio par action). Une action refusée ne change rien et produit `ACTIVITY_REJECTED` `{ reason: "game", error }` pour son seul émetteur.

### `ActivityGameState`

`{ session_id, rev, game }`. `rev` croît à chaque changement visible par cette personne ; le client ignore une vue dont `rev` n’est pas supérieur au sien. `game` :

| Champ | Contenu |
| --- | --- |
| `kind` | `connect4` ou `chess` |
| `phase` | `lobby`, `playing`, `round_over` (5 s avant la manche suivante d’une série), `match_over` |
| `options` | `{ series, opening, announce, rules }` |
| `seats` | `[UserId, UserId] \| null` : les deux joueurs de la manche, dans l’ordre des places |
| `you` | `0`, `1` ou `null` (spectateur, ou participant non assis) |
| `starter` | place qui commence la manche (aux échecs, celle qui a les Blancs) |
| `match`, `round`, `series_rounds` | numéro du match (augmente à chaque revanche), de la manche, nombre de manches de la série |
| `rounds` | résultats des manches du match : `{ winner, reason, aborted, starter, moves }` |
| `score` | `[a, b]` en demi-points (une nulle vaut 1 pour chacun) |
| `rematch` | `[bool, bool]` : qui a demandé la revanche |
| `result`, `concluded` | résultat de la dernière manche, résultat du match une fois conclu |
| `next_round_ms` | délai avant la manche suivante, en `round_over` |
| `board` | vue du plateau propre au jeu (ci-dessous) |
| `journal` | `{ round, from, entries }` : coups de la manche à partir de l’indice `from` ; une vue complète part de `0`, une vue suivante ne porte que les nouveaux coups, et une reprise de coup renvoie `from` plus petit. Un `from` plus grand que ce que tient le client (trou) ou une autre `round` : le client envoie `{ "type": "sync" }` et reçoit la vue complète |

### Actions communes (opcode 15)

| `type` | Qui | Effet |
| --- | --- | --- |
| `configure` | hôte, salon de partie | `{ options: { series, opening, announce, rules } }` remplace toutes les options |
| `start` | hôte, salon de partie, deux joueurs connectés | lance la première manche |
| `resign` | joueur, manche en cours | perd la manche (le client demande une confirmation) |
| `rematch`, `rematch_cancel` | joueur, match conclu | revanche quand les deux l’ont demandée ; les couleurs ou le premier joueur s’inversent |
| `lobby` | hôte, match conclu | retour au salon de partie pour changer les options |
| `sync` | participant | renvoie à l’émetteur sa vue complète |

`series` : `1`, `3` ou `5` (manche unique, au meilleur des trois, des cinq). `opening` : `host`, `guest` ou `random` (aux échecs : l’hôte a les Blancs, les Noirs ou une couleur tirée au sort) ; le premier joueur alterne ensuite à chaque manche et à chaque revanche. `announce` (vrai par défaut) : la fin d’un match non annulé poste une fiche de score dans le salon.

Un joueur qui quitte la session (ou dont la grâce de 30 s expire) pendant une manche la perd (`abandon`). Une manche annulée (`aborted`) après une manche jouée compte aussi comme un abandon.

Dans un salon vocal, une place de jeu suit la connexion au gateway et non la présence vocale : quitter le vocal, ou recharger la page (le client web ne rétablit pas la voix après un F5), ne fait ni perdre la place ni passer à `connected: false` ; seule une coupure du gateway plus longue que la grâce de 30 s retire la place. Rejoindre une table exige toujours d’être dans le salon vocal (règle J52).

`score` est celui du match en cours : une revanche ouvre un nouveau match (`match` + 1) à 0–0.

### Puissance 4

- `rules` : `{ turn_s }` avec `turn_s` dans `0` (sans limite), `15`, `30` ou `60`.
- Action : `{ "type": "drop", "column": 0..6 }`.
- `board` : `{ grid (7 colonnes de 6 cases, du bas vers le haut, 0, 1 ou null), turn, starter, winning ([[colonne, ligne]] de toutes les cases gagnantes), last, moves, full ([bool] par colonne), over, timer_ms, turn_ms, strikes }`.
- Temps dépassé : le serveur joue d’office la colonne libre la plus centrale (`auto: true` dans le journal) ; deux dépassements de suite font perdre la manche (`inactivity`).
- Fins : `four_in_a_row` (quatre directions), `board_full` (nulle), `inactivity`, `resignation`, `abandon`.
- Journal : `{ column, row, seat, auto }`.

### Échecs

- `rules` : `{ base_s, increment_s, takeback, auto_draw }`. `base_s` vaut `0` (sans pendule) ou de 30 à 10 800 ; `increment_s` de 0 à 60. Préréglages de l’interface : 1+0, 2+1, 3+0, 3+2, 5+0, 5+3, 10+0, 10+5, 15+10, sans pendule.
- Actions : `move` et `premove` `{ uci }` (`e2e4`, `e7e8q`, roque en `e1g1`), `premove_cancel`, `draw_offer`, `draw_accept`, `draw_decline`, `draw_claim`, `takeback`, `takeback_accept`, `takeback_decline`, `abort`.
- Coups anticipés : 5 au plus par joueur, joués dès que leur tour vient s’ils sont encore légaux (sinon la file se vide), 0,1 s décompté par coup anticipé joué.
- Nulle proposée : une proposition par coup adverse ; proposer quand l’adversaire a déjà proposé vaut acceptation ; jouer un coup décline la proposition reçue.
- Reprise de coup (`takeback`, si les deux joueurs l’ont activée au salon) : une demande par coup ; acceptée, elle retire le dernier coup du demandeur (et la réponse adverse s’il y en a une).
- `auto_draw` vrai (défaut) : triple répétition et 50 coups terminent la partie ; faux, elles se réclament par `draw_claim` et deviennent automatiques à cinq répétitions ou 75 coups.
- Premier coup : 15 s, 20 s ou 60 s selon la cadence pour jouer son premier coup, sinon la manche est annulée (`first_move_timeout`). Annulation volontaire (`abort`) tant que le joueur n’a pas joué.
- `board` : `{ fen, start_fen, turn, check, last { from, to }, legal ({ from: [to] } du joueur au trait), premoves (sa file, pour lui seul), white_ms, black_ms, running, clock, increment_ms, first_move_ms, draw_offer, can_offer_draw, takeback, can_take_back, takeback_enabled, claim, abortable, over, termination }`.
- Fins : `checkmate`, `resignation`, `timeout`, `stalemate`, `agreement`, `repetition`, `fivefold_repetition`, `fifty_moves`, `seventy_five_moves`, `insufficient_material`, `timeout_vs_insufficient` (temps écoulé face à un matériel qui ne peut pas mater : nulle), `first_move_timeout`, `aborted`, `abandon`.
- Journal : `{ uci, san, fen, color, clock_ms, premove }`.
- PGN (`GET …/pgn`) : en-têtes `Event`, `Site`, `Date`, `Round`, `White`, `Black`, `Result`, `TimeControl` (`base+incrément` ou `-`), `Termination`, `FEN` et `SetUp` pour une position de départ différente, temps de pendule `[%clk]` après chaque coup.

### Fiche de score

À la fin d’un match non annulé dont `announce` est vrai, le serveur enregistre un `GameResult` (`activity_results`, migration `0052`) et poste au nom de l’hôte un message `rcord://game/<result_id>` dans le salon de la session (texte, vocal ou MP). `GameResult` : `{ result_id, session_id, activity_id, channel_id, guild_id?, summary, created_at }` ; `summary` : `{ kind, match, board, seats, score, series, options, winner, reason, rounds, moves, record, ended_at }`, `record` portant pour les échecs la cadence, les coups SAN, les temps et la fin. Un message dont le contenu n’est que ce lien s’affiche comme une carte (résultat, score, « Revanche », « Regarder », « Exporter le PGN », et « Bilan » pour une partie d’échecs, depuis J58-HS-c). Un message dont le contenu n’est que `rcord://review/<result_id>` (posté par « Partager le bilan dans le salon ») s’affiche comme la carte du bilan : joueurs, précisions, ouverture et « Ouvrir le bilan » (`GET /activities/results/{result_id}/review/card`) ; jamais dans une conversation secrète, où le lien reste du texte. L’écran de fin des échecs retrouve la partie archivée de sa manche par `GET /activities/{session_id}/result?match=N`.

## 7. Bots, Sketch & Guess et Quiz (J53b)

### Bots des duels

- `options.bot` : clé d’un niveau, ou absent (humain contre humain). Puissance 4 : `easy`, `medium`, `hard`, `master`. Échecs : `400` et `800` (moteur maison), `1350`, `1500`, `1800`, `2000`, `2400` (Stockfish). `configure` refuse un niveau indisponible (`bot_unavailable`).
- Avec un bot, l’hôte lance seul : le bot prend l’autre place, les autres participants regardent. `opening` garde son sens (aux échecs, `guest` donne les Blancs au bot).
- Vue : `bot` `{ seat, level, label }` ou `null`, `bot_levels` `[{ key, label, engine (house | stockfish), available, note (stockfish_missing | out_of_range | null) }]`, `thinking` (vrai pendant le calcul du bot).
- Le calcul tourne hors du runtime (`spawn_blocking` pour le moteur maison, processus Stockfish pour les autres niveaux) puis attend 250 à 500 ms avant de jouer (sous une pendule, jamais plus que le temps de réflexion alloué). Chaque coup proposé est revérifié par le moteur de règles ; un coup illégal, une absence de réponse ou une file Stockfish saturée donne droit à un second essai, puis annule le match sur `engine_failure` (`aborted`, sans fiche de score). Un calcul sans réponse au bout de 20 s compte comme un échec.
- Le bot accepte la revanche d’office et répond aux propositions de nulle d’après son évaluation ; une reprise de coup (si `takeback` est actif) est acceptée et retire deux demi-coups. Le PGN le nomme (`[Black "Bot rcord (800 Elo)"]`).
- Stockfish ne reçoit que `uci`, `setoption` (`Threads 1`, `Hash 16`, `UCI_LimitStrength`, `UCI_Elo`), `ucinewgame`, `isready`, `position fen <FEN du serveur>` et `go movetime <50 à 500>`.
- Bilan de partie (J58-HS-b, `rest-api.md`) : un processus Stockfish par bilan, gardé le temps de la partie analysée, qui ne reçoit que `uci`, `setoption` (`Threads 1`, `Hash 16`, `UCI_LimitStrength false`, `MultiPV 3`), `ucinewgame`, `isready`, `position fen <FEN du serveur>` et `go depth <4 à 24> movetime <20 à 2000>`. Chaque ligne `info … multipv N … pv …` est lue au plus sur 8 coups, revérifiée par le moteur de règles et ramenée au point de vue des Blancs ; une ligne illégale est écartée. Un bilan attend que les bots en partie aient fini de calculer (5 s au plus) avant chaque position.

### Sketch & Guess (`rcord:sketch`)

- 1 à 12 joueurs. Seul au lancement : entraînement (`board.solo`) avec chrono `solo_s` (`0`, `60` ou `90`), sans devinettes ni points.
- `options` : `{ rounds (2 à 5), draw_s (60, 75, 90), hints (0 à 3), pack, custom_only, solo_s, announce, gallery, custom_words (lecture seule) }`.
- Actions : `configure`, `words` `{ words: "a, b" | ["a", "b"] }` (hôte, 100 mots de 2 à 30 caractères, lettres, espaces, tirets et apostrophes ; 8 Kio au plus), `start` ou `rematch` (hôte), `choose` `{ index }` (dessinateur, 15 s, sinon tirage), `draw` `{ ops }` (dessinateur, 24 ops au plus), `guess` `{ text }` (100 caractères), `vote` `{ up }`, `finish` et `next` (solo), `stop` et `lobby` (hôte).
- Ops de dessin : celles du tableau blanc (`stroke` par morceaux de 256 points, `remove`, `clear`) plus `background` `{ color }` et `restore` `{ id }` (annule un `remove`). Bornes par tour : 30 000 points, 2 000 traits, 6 000 ops ; au-delà, `canvas_full`.
- `board` : `{ solo, round, rounds, order, ranking [{ user_id, score, found, drawn, rank }], turn, packs, custom (hôte, salon), words (fin de partie), limits }` ; `turn` : `{ number, round, stage (choosing | drawing | recap), drawer, choices (dessinateur seul), word (dessinateur, trouveurs, récapitulatif), mask, deadline_ms, total_ms, found, you_found, guessers, background, points, items, votes, your_vote, drawer_points, ended, drawer_present }`.
- Le mot ne sort que dans la vue du dessinateur, de ceux qui l’ont trouvé et au récapitulatif ; `mask` montre `null` pour une lettre cachée et dévoile `hints` lettres réparties sur le tour, jamais plus de la moitié.
- Devinette : comparaison sans casse ni accents ni ponctuation (`fold_guess`) ; à une lettre près (`within_one`), l’entrée `close` n’est visible que de son auteur (« Vous chauffez ! »). Un joueur qui a trouvé n’écrit plus qu’aux autres trouveurs (`finders`).
- Points : 50 + 450 × temps restant / temps total pour un devineur ; le dessinateur reçoit la somme des points des devineurs divisée par leur nombre. Le tour finit quand tout le monde a trouvé, au temps écoulé, ou quand le dessinateur part (`drawer_left`, après la grâce de 30 s).
- Journal du tour : `{ t: "op", op }`, `{ t: "chat", user, text }`, `{ t: "close", user, text }`, `{ t: "finders", user, text }`, `{ t: "found", user, points }` ; une entrée hors de l’audience d’un participant lui parvient comme `{ t: "hidden" }`.

### Quiz (`rcord:trivia`)

- 1 à 16 joueurs. `options` : `{ categories ([] = toutes), count (5, 10, 15, 20), answer_s (15, 20), source (bank | import), announce, review, import ({ title, count } ou null, lecture seule) }`.
- Actions : `configure`, `start` ou `rematch`, `review` (rejoue les questions manquées), `answer` `{ choice: 0..3 }` (une fois, verrouillée), `next` (hôte, après la révélation), `stop`, `import_clear`, `lobby`.
- Les choix sont mélangés par le serveur à chaque partie ; `board.question.reveal` reste `null` tant que la question est ouverte : ni la bonne réponse, ni l’explication, ni la répartition ne quittent le serveur avant. La révélation arrive au temps écoulé ou quand tous les joueurs ont répondu (aussitôt en solo).
- Points : 1 000 à 500 selon la vitesse pour une bonne réponse, plus 100 par bonne réponse consécutive au-delà de la première (500 au plus).
- `board` : `{ solo, stage (question | reveal | standings), source, title, question { id, number, total, text, category, choices, your_choice, answered, players, reveal { answer, counts, explanation, source } }, deadline_ms, limit_ms, ranking [{ user_id, score, correct, answered, streak, best_streak, gain, bonus, last_correct, rank }], categories, review { enabled, count }, limits }`. À plusieurs, la révélation dure 6 s et le classement 4 s ; en solo, la suite attend `next`.
- Format d’import : `{ title?, questions: [{ question, choices: [4 textes distincts], answer: 0..3, explanation?, source?, category? }] }`, 50 questions au plus, champs inconnus refusés, texte brut sans balise ni caractère de contrôle.

### Vues partielles

Pour Sketch & Guess, une vue suivante peut n’être qu’un delta : `{ kind, delta: true, journal }`, sans `phase` ni `board`. Le client le fusionne dans la vue qu’il tient pour la même `journal.round` ; sans vue, ou pour une autre `round`, il demande `sync`. Une vue complète est toujours envoyée à l’arrivée, après `sync` et à chaque changement de `board`.

### Fiche de score

`summary` d’une partie à plusieurs : Sketch `{ kind, match, solo, rounds, turns, ranking, ended_at }`, Quiz `{ kind, match, solo, source, title, questions, ranking, ended_at }`. Une partie solo ne poste pas de fiche.

## 8. Poker Texas Hold'em No Limit (J53c)

### Table et options (`rcord:poker`)

- 1 à 8 participants joueurs (`POKER_SEATS_MAX`), robots compris. Le lancement exige deux places occupées au moins (`need_two_players`) et huit au plus (`table_full`) ; seul, l'hôte ajoute des robots.
- `options` : `{ stack (500, 1000, 2000, 5000), small_blind (5, 10, 25 ; la grosse blinde vaut le double), progression (off | minutes | hands), every (0 si off ; 5, 10 ou 15 minutes ; 10, 20 ou 30 mains), turn_s (15, 30, 45), bots ([beginner | intermediate | confirmed | expert], 7 au plus), announce }`. Un champ inconnu ou une valeur hors liste donne `invalid_options`.
- Montée des blindes : multiplicateurs 1, 2, 3, 5, 8, 10, 15, 20, 30, 50, 75, 100, 150 et 200 de la blinde de départ ; le niveau change à la première main distribuée après l'échéance. La vue annonce le niveau suivant (`blinds.next`, `in_hands` ou `at`).
- Places tirées au sort à chaque partie, premier bouton tiré au sort parmi elles. Jetons virtuels uniquement, sans valeur monétaire : aucun lien avec l'économie de Nex ni avec de l'argent réel.

### Actions (opcode 15)

- `configure` `{ options }`, `start`, `rematch` (même table, mêmes réglages), `lobby` : hôte seulement.
- `act` `{ kind: fold | check | call | bet | raise | all_in, to? }` : `to` est la mise totale du tour pour `bet` et `raise`, comprise dans `legal.bet` ou `legal.raise`. Refus : `not_your_turn`, `illegal_move`, `invalid_bet`.
- `muck` `{ value }` : préférence de la place, vraie par défaut à chaque partie ; à l'abattage, une main qui ne peut gagner aucun pot est cachée si elle vaut `true`, montrée sinon.
- `show` : pendant le paiement, montre une main non couchée (vainqueur sans abattage compris). `back` : met fin à l'état « absent ».

### Règles appliquées par le serveur

- Paquet de 52 cartes mélangé par `OsRng` à chaque main, carte brûlée avant le flop, le turn et la river.
- Bouton mort : la grosse blinde avance d'une place vivante, la petite blinde prend la place de l'ancienne grosse blinde (elle ne paie rien si ce joueur est éliminé) et le bouton celle de l'ancienne petite blinde. En tête-à-tête, le bouton paie la petite blinde, parle en premier avant le flop et en dernier après.
- Relance minimale : la dernière relance complète, la grosse blinde au départ. Un tapis inférieur à une relance complète ne rouvre pas les enchères pour qui a déjà parlé. Ce qu'un joueur doit suivre est plafonné par ce que l'adversaire encore en main le plus couvert peut engager : une grosse blinde à tapis pour moins que la petite ne laisse aucune décision. Une mise non suivie revient à son auteur (action `returned` du journal).
- Pots : construits par niveaux de mise, mises des joueurs couchés comprises ; un pot se partage à parts égales entre les meilleures mains qui y ont droit, et chaque jeton indivisible va, un par un, au premier gagnant à gauche du bouton.
- Abattage : montre en premier le dernier à avoir misé ou relancé à la river, sinon le premier joueur en main à gauche du bouton. Quand plus personne ne peut miser après un tapis, les mains sont retournées (`tabled`) et le tableau se dévoile carte par carte.
- Temps de parole : à l'échéance, parole si elle est gratuite, sinon la main se couche (`auto` dans le journal). Après deux échéances de suite, la place passe « absente » et ses décisions tombent au bout de 1,5 s, jusqu'à `back`.
- Un joueur sans jetons est éliminé et devient spectateur ; plusieurs éliminés d'une même main sont classés par tapis de départ de la main. Un joueur qui quitte la session abandonne : son tapis sort du jeu et il prend la dernière place disponible. La partie se termine au dernier tapis, ou quand il ne reste plus d'humain en jeu.

### Vue

- `board` : `{ server_now, muck, seats, hand, blinds, lobby { humans, seats, max }, ranking, hands_played, total }`.
- `seats[]` : `{ seat, user_id | null, bot { level, label } | null, stack, bet, in_hand, folded, all_in, last, cards, out (rang d'élimination), left, away, connected }`.
- `hand` : `{ number, button, sb, bb, small_blind, big_blind, street, board, stage (betting | runout | payout), pots [{ amount, eligible }], pot, current, full_raise, to_act, deadline, legal, tabled, log, result }`. `legal` n'est envoyé qu'à la place qui doit parler : `{ fold, check, call, bet { min, max } | null, raise { min, max } | null, all_in }`.
- `result` : `{ uncontested, pots [{ amount, eligible, winners [{ seat, amount, hand { label, category, best } }] }], shown [{ seat, hand }], mucked }`. `best` donne les cinq cartes retenues, `label` le libellé français (« Full aux Rois par les 9 »).
- Secret : `cards` d'une place n'est rempli que pour la place elle-même, ou pour une main montrée et non couchée. Une main couchée n'est jamais révélée, ni dans la vue ni dans le journal. Les spectateurs ne reçoivent aucune carte cachée.
- Journal : une entrée par main terminée `{ number, small_blind, big_blind, button, board, players [{ seat, start, end, won, cards, label }], actions, pots [{ amount, winners }], uncontested }`, avec la même règle de secret. Au-delà de 80 mains, les 60 dernières sont gardées ; `journal.round` vaut `(match << 16) | coupes`, si bien qu'un client qui arrive après une coupe reçoit l'historique depuis le début.

### Robots

- Niveaux `beginner` (Débutant), `intermediate` (Intermédiaire), `confirmed` (Confirmé), `expert` (Expert), libellé « Robot N · Niveau ». Un robot ne reçoit que sa propre vue (`BotView` : ses cartes, le tableau, les mises, les tapis), jamais les cartes des autres.
- Décision hors du runtime : score de Chen avant le flop, équité par Monte-Carlo ensuite (0, 150, 400 ou 800 tirages selon le niveau), texture du tableau, cotes du pot, bluffs dosés ; toute décision est ramenée à une action légale. Pause naturelle de 350 à 900 ms, plus 600 ms après une distribution.

### Fiche de score

`summary` : `{ kind: "poker", match, hands, solo, bots, ranking [{ seat, user_id, bot, rank, stack, left }], options, ended_at }`, postée si `announce` est actif et qu'au moins une main a été jouée. `GameResultCard` nomme les robots par leur libellé.

## 9. Jeux de soirée et classements de serveur (J54)

Trois moteurs `GameEngine` qui ne sont pas des duels, dans `crates/rcord-server/src/activities/games/` (`codenames.rs`, `gartic.rs`, `petitbac.rs`). Ils suivent les règles de la section 6 : vue par personne calculée par `state_for`, phases `lobby`, `playing`, `match_over` (plus `round_over` et `reveal` selon le jeu), `rematch` et `lobby` réservés à l'hôte, `sync` pour redemander la vue complète. Aucune route ni opcode à part : tout passe par l'opcode 15 et la vue de l'opcode 16.

### Mots Codés (`rcord:codenames`)

- 1 à 12 participants joueurs (`CODENAMES_PLAYERS_MAX`). Mode `versus` à partir de 4 joueurs (`VERSUS_MIN`), deux équipes `red` et `blue` avec un Maître-Espion chacune ; mode `coop` de 1 à 3 joueurs, tous Agents, contre un Maître-Espion robot du serveur, en `coop_turns` tours (5 à 12).
- `options` : `{ timer_s (0 = illimité, 60, 90, 120), coop_turns, announce }`. Grille de 25 mots tirée par `OsRng` dans `data/games/codenames_fr.json` (plus de 600 mots, embarquée par `include_str!`, jamais servie au client) : 9 cartes pour l'équipe qui commence (tirée au sort), 8 pour l'autre, 7 témoins, 1 Assassin.
- Actions : `seat` `{ team, role (spymaster | agent) }`, `balance` et `shuffle` (hôte, salon de partie : répartition équitable ou tirage au sort des équipes), `configure` `{ options }`, `start`, `clue` `{ word, number }` (`number` : entier de 0 à 9, ou la chaîne "inf" ou "∞" pour ∞) (Maître-Espion de l'équipe qui joue), `pick` `{ card }` (pastille d'Agent, réversible), `reveal` `{ card }`, `pass`, `stop`, `lobby`, `rematch`.
- Indice validé par le serveur : un seul mot de 24 caractères au plus, ni un mot non révélé de la grille, ni une variante de casse ou d'accents, ni une sous-chaîne de 3 lettres et plus d'un tel mot (`invalid_clue`). Au plus nombre + 1 essais, au moins un ; 0 et ∞ laissent les essais libres jusqu'à une erreur ou `pass`. Témoin ou carte adverse : fin du tour ; Assassin : défaite immédiate ; la dernière carte d'une équipe la fait gagner, même retournée par l'adversaire.
- Vue : `{ phase, options, match, server_now, seats, you { team, role }, mode_hint, board }` avec `board` = `{ mode, starting, turn, stage (clue | guess), clue { word, number (null pour ∞), left } | null, deadline_ms, turns_left, cards [{ index, word, color | null, revealed }], picks, remaining { red, blue }, history, teams, spymasters, ended, winner, reason, key }`. `color` d'une carte non révélée n'est rempli que pour un Maître-Espion (`key: true`) : un Agent ou un spectateur ne reçoit jamais la clé.
- Fiche de score : `{ kind: "codenames", match, mode, winner, reason, teams, spymasters, remaining, clues, turns, ended_at }`.

### Téléphone Arabe Dessiné (`rcord:gartic`)

- 1 à 12 participants joueurs (`GARTIC_PLAYERS_MAX`) : carnets parallèles à partir de 3, alternance courte à 2 (`DUO_STEPS`, 4 pages), entraînement libre à 1 (`SOLO_STEPS`, 4 pages, le serveur propose la première phrase).
- `options` : `{ pace (classic | express | custom), write_s, draw_s, post_summary, announce }` ; Classique 45 s / 90 s, Express 30 s / 45 s, personnalisé dans `WRITE_CHOICES` et `DRAW_CHOICES`.
- Actions : `configure`, `start`, `write` `{ text }` (120 caractères au plus, brouillon gardé), `draw` `{ ops }` (24 opérations au plus par action, bornes `PAGE_POINTS_MAX`, `PAGE_ITEMS_MAX`, `PAGE_OPS_MAX` par page), `done` `{ done }` (« Terminé », réversible tant que l'étape court), `album` `{ move (prev | next | notebook | auto | finish) }` (hôte), `react` `{ page, reaction }` sur le carnet affiché (`rire`, `bravo`, `coeur`, `surprise`, `feu`), `stop`, `lobby`, `rematch`.
- Permutation des carnets sans collision pour tout N ; chacun ne reçoit que l'étape précédente du carnet qu'il traite. Le brouillon part d'office à l'échéance ; l'étape passe dès que tous les joueurs ont « Terminé ». Un joueur parti laisse une page vide marquée, la partie n'attend pas.
- Vue : `{ phase, options, match, server_now, solo, players, play, album, journal }`. `play` : `{ step, steps, task (write | draw), deadline_ms, prompt, draft, done, ready, total }` ; `album` (phase `reveal`) : `{ notebook, cursor, seen, auto, notebooks [{ owner, pages }], pages [{ index, author, task, text | points, background, blank, reactions, mine }] }`, même vue chez tous et pages dévoilées jusqu'au curseur de l'hôte. Les traits voyagent par le journal par différences (`delta`) de la section 6.
- Fiche de score : `{ kind: "gartic", match, solo, players, notebooks, steps, pace, notebook, ended_at }` ; `notebook` (extrait du carnet le plus applaudi, seulement si l'hôte a coché `post_summary`) : `{ owner, grid, pages [{ task, author, text | background, strokes [{ c, w, t, p }], blank }] }`, coordonnées divisées par `EXCERPT_GRID`, 900 points par page et 40 Kio au plus ; au-delà de la taille d'une fiche, l'extrait est retiré.

### Petit Bac (`rcord:petitbac`)

- 1 à 12 participants joueurs (`PETITBAC_PLAYERS_MAX`) ; seul, contre-la-montre sans contestation.
- `options` : `{ rounds (3 à 8), timer_s (60, 75, 90), rare_letters (K Q W X Y Z exclues par défaut), categories (7 à 40 noms, de `PER_ROUND` à `POOL_MAX` ; banque du serveur ou personnelles, 10 personnelles au plus, 2 à 32 caractères dont deux lettres, sans doublon à la casse et aux accents près), announce }`. Chaque manche tire 7 catégories (`PER_ROUND`) et une lettre par `OsRng`, sans répétition dans la partie.
- Actions : `configure`, `start`, `answer` `{ texts }` (brouillon de la grille, 40 caractères par case), `bac` (« Stop ! », accepté quand chaque case de la grille de l'auteur est remplie, `not_ready` sinon ; 10 s annoncées, `STOP_GRACE` ; seul, la manche se ferme aussitôt et les secondes restantes s'ajoutent en bonus), `contest` `{ category, user_id }`, `vote` `{ contest, keep }`, `next` (hôte), `stop`, `lobby`, `rematch`.
- Correction : initiale contrôlée par le serveur (accents et casse ignorés), 10 points pour une réponse unique, 5 pour une réponse partagée (même clé une fois pliée), 0 pour une case vide ou fausse. Une contestation ne peut venir que d'un joueur qui n'a pas donné la même réponse (`illegal_move` sinon) ; elle compte un vote « refuser » de son auteur, se tranche à la majorité des joueurs concernés, l'égalité garde la réponse. La correction se ferme par `next` ou au bout de 45 s (`REVIEW_TIME`).
- Vue : `{ phase, options, match, server_now, solo, players, bank, round, ranking [{ user_id, score }], history }`. `round` : `{ number, rounds, letter, categories, stage (writing | countdown | review), deadline_ms, stop_by, mine, filled, answers, contests }` ; `answers` (les grilles des autres) n'est envoyé qu'en correction, avec `points` et `bonus` ; `contests[]` : `{ index, category, text, by, voters, keep, refuse, refused, mine }`.
- Fiche de score : `{ kind: "petitbac", match, solo, rounds, letters, ranking, ended_at }`.

### Classements de serveur

- Migration `0053` : `activity_stats (guild_id, game_id, user_id, games_played, wins, best_score, updated_at)` et `guild_activity_settings (guild_id, stats_enabled)`. Absence de ligne = classements actifs.
- Alimentés par les huit jeux natifs (`ranked_game`) à chaque fin de partie, seulement dans un serveur, avec au moins deux humains classés : jamais en MP, jamais en solo, en coopération ni contre un robot. `best_score` n'est tenu que pour les jeux à score (Sketch & Guess, Quiz, Poker, Petit Bac) ; Téléphone Arabe compte les parties jouées seulement.
- REST : `GET /guilds/{id}/activity-stats` (membre) → `{ enabled }` ; `PATCH` `{ enabled }` et `DELETE ?game_id=` (`MANAGE_GUILD`, `game_id` absent = tout le serveur) → `{ removed }` ; `GET /guilds/{id}/activity-stats/board?game_id=` (membre) → `{ guild_id, game_id, enabled, entries [{ user_id, games_played, wins, best_score, rank }], you }`, Top 10 (`ACTIVITY_STATS_TOP`) trié par victoires, meilleur score puis parties, `you` toujours rempli pour qui a une ligne. Un ancien membre disparaît du classement.
- Gateway : `GUILD_ACTIVITY_STATS_UPDATE` `{ guild_id, game_id | null, enabled }` aux membres du serveur après une partie classée, un réglage ou une remise à zéro.
- Records : quand une partie bat un record personnel ou le record du serveur, la fiche de score porte `records [{ user_id, score, previous, server }]` ; une première partie ne bat aucun record (pas d'ancien score).

### Interface

- Composants chargés par `import()` : `CodenamesRoom`, `GarticRoom`, `PetitBacRoom`, `ActivityLeaderboard`, `GuildActivities` (onglet « Activités » des paramètres du serveur), `PartyPodium` ; vues pures `codenamesView.ts`, `garticView.ts`, `petitbacView.ts`, `partyResults.ts`, `activityStatsView.ts`.
- Onglet « Classement » de la scène dans le salon de partie et en fin de partie, masqué en MP, en mode réduit et quand l'administrateur l'a désactivé. La carte de fin (`GameResultCard`) montre podium, records battus et « Rejouer » (revanche dans la session vivante, nouveau lancement dans le même salon sinon).
- Plein écran commun (`lib/fullscreen.ts`, `lib/idleChrome.ts`) : API native, repli en fenêtre thémée si elle est refusée, barre effacée après 3 s, Échap. Couches : `--z-drawer` 20, `--z-banner` 25, `--z-stage` 28, `--z-pip` 32, `--z-fullscreen` 36, `--z-popover` 40, `--z-modal` 100, `--z-toast` 200 dans `theme.css`, aucune valeur brute ailleurs.
