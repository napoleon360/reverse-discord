# Gateway WebSocket

URL : `GET /gateway` (WSS derrière Caddy).

| Opcode | Nom | Sens |
| --- | --- | --- |
| 0 | Dispatch | S → C |
| 1 | Heartbeat | bidirectionnel |
| 2 | Identify | C → S (`token`) |
| 3 | Presence Update | C → S (`status`) |
| 4 | Voice State Update | C → S (`guild_id`, `channel_id`, `self_mute`, `self_deaf`, `self_stream`, `self_video`, `whisper_targets` facultatif depuis J24) |
| 6 | Resume | C → S (`token`, `session_id`, `seq`) |
| 7 | Reconnect | S → C, sans charge utile : le serveur va fermer la connexion, le client doit en rouvrir une |
| 9 | Invalid Session | S → C (`d` = reprise possible, toujours `false` pour l’instant) |
| 10 | Hello | S → C (`heartbeat_interval`) |
| 11 | Heartbeat ACK | S → C |
| 12 | Voice Signal | C → S (`user_id`, `kind`, puis `sdp` ou `candidate`) |
| 13 | Voice Speaking | C → S (`speaking`) |

Trame JSON : `{ "op", "d", "s", "t" }`. `s` est le numéro de séquence de la session : chaque `Dispatch` envoyé au client porte le suivant, à partir de 1 pour `READY`.

## Identifiants

Tous les identifiants (`id`, `guild_id`, `channel_id`, `user_id`, `message_id`, `role_id`, `target_id`, listes `role_ids`…) sont des snowflakes de 64 bits écrits en **chaînes décimales**, par exemple `"114677123456789012"`. Ils dépassent 2^53 et ne tiennent donc pas dans un `Number` JavaScript. Le serveur émet toujours des chaînes ; en entrée il accepte une chaîne décimale ou un entier JSON non signé. Les masques de permissions (`permissions`, `allow`, `deny`), les positions et les numéros de séquence restent des nombres.

## Cycle de session

0. Ouverture (J15) : `GET /gateway` en `wss://` derrière le proxy (`ws://` seulement vers `localhost` ou `127.0.0.1`), l’adresse se déduisant de celle de l’API. Une requête en clair venue d’une autre machine reçoit 403 (`code` 40030) ; un en-tête `Origin` présent doit être une origine admise (`RCORD_ALLOWED_ORIGINS`, ou en son absence `localhost`, `127.0.0.1`, `[::1]` et les origines de l’application de bureau) ou désigner le même hôte et le même port que l’en-tête `Host`, sinon 403 avant l’ouverture. Un client natif, qui n’envoie pas d’`Origin`, n’est pas concerné.
1. Le serveur envoie `Hello` dès l’ouverture, avec `heartbeat_interval` en millisecondes (`RCORD_GATEWAY_HEARTBEAT_MS`, 45 000 par défaut).
2. Le client doit envoyer `Identify` (ou `Resume`) avec un jeton de session valide dans les 10 secondes. Sans cela, ou avec un jeton inconnu, révoqué ou expiré, le serveur envoie `Invalid Session` (`d: false`) puis ferme la connexion. Un `Heartbeat` ne prolonge pas ce délai.
3. Après `READY`, le serveur revérifie le jeton toutes les 60 secondes : une déconnexion (`POST /auth/logout`) ou une expiration ferme le socket avec `Invalid Session`. Il le revérifie aussi aussitôt quand des sessions de l’utilisateur sont révoquées par une autre route (changement de mot de passe, révocation d’une session par `DELETE /auth/sessions/{id}` ou de toutes les autres par `DELETE /auth/sessions`, activation de la double authentification, suppression du compte, désactivation, révocation ou réinitialisation par l’administrateur) : les connexions dont le jeton n’est plus valide reçoivent `Invalid Session` et sont fermées sans attendre, les autres continuent. Le signal interne qui déclenche ce contrôle (`SESSIONS_REVOKED`) n’est transmis au client ni en direct ni dans un rejeu de `Resume`, mais il consomme un numéro de séquence : un client peut voir un trou dans `s`, sans conséquence. Un compte désactivé ou supprimé n’a plus de jeton valide. Chaque vérification réussie met à jour la dernière activité de la session (`last_seen_at` de `GET /auth/sessions`), au plus une fois par minute. Le serveur ne compare que l’empreinte SHA-256 du jeton : le jeton lui-même n’est jamais écrit en base.
4. `Heartbeat` reçoit toujours `Heartbeat ACK`. Une connexion qui passe deux intervalles sans envoyer de `Heartbeat` est fermée avec le code de fermeture WebSocket `4009`. Seul `Heartbeat` compte : les autres trames ne prolongent pas le délai. La session reste reprenable.
5. `Resume` rejoue dans l’ordre les `Dispatch` de séquence supérieure à `seq`, puis envoie `RESUMED`. La session reste reprenable 120 secondes après la coupure et garde les 256 derniers événements ; au-delà, ou pour une session inconnue, le serveur répond `Invalid Session` sans fermer et le client doit refaire `Identify`. Huit sessions au plus par utilisateur.
6. Après un `Identify` qui suit une reprise refusée, le nouveau `READY` ne rejoue rien : le client doit recharger par l’API REST ce qu’il affiche (guildes, salons, membres, rôles, messages du salon ouvert, messages privés). L’interface web le fait d’elle-même.

Limites : une trame ou un message de plus de 64 Kio ferme la connexion ; `RCORD_MAX_WS_CONNECTIONS` connexions simultanées au plus (HTTP 503 au-delà) ; un envoi vers le client qui n’aboutit pas en 10 secondes ferme la connexion.

## Fermetures décidées par le serveur

| Cause | Ce que le client reçoit | Ce qu’il doit faire |
| --- | --- | --- |
| Deux intervalles sans `Heartbeat` | fermeture WebSocket, code `4009` | rouvrir une connexion et envoyer `Resume` |
| File d’envoi de la connexion pleine (256 trames en attente) | les trames déjà en file, puis `Reconnect` (opcode 7), puis fermeture avec le code `4010` | rouvrir une connexion et envoyer `Resume` ; les événements des 256 dernières séquences sont rejoués |
| Session en retard sur le flux d’événements du serveur | `Reconnect` (opcode 7), puis fermeture avec le code `4010` | rouvrir une connexion et envoyer `Resume` ; il est refusé par `Invalid Session`, le client refait `Identify` et recharge son état |
| Session reprise par une autre connexion | `Reconnect`, puis fermeture avec le code `4010` | rien de plus : l’autre connexion a pris le relais |
| Jeton refusé | `Invalid Session` (`d: false`), puis fermeture | se reconnecter par `POST /auth/login` |

Le flux d’événements du serveur est un tampon partagé de `RCORD_GATEWAY_EVENT_BUFFER` événements (1024 par défaut). Une session qui prend plus de retard que cela a perdu des événements : le serveur la détruit au lieu de continuer avec un trou, ce qui force le rechargement complet décrit plus haut. Aucun événement n’est donc perdu en silence. `GET /metrics` compte ces cas dans `gateway_sessions_lagged_total`, et les fermetures pour silence dans `gateway_heartbeat_timeouts_total`.

## Présence

`Presence Update` (`status` : `online`, `idle`, `dnd` ou `offline`) change le statut de l’utilisateur, 5 changements au plus par 10 secondes. Le statut choisi est enregistré en base (`users.presence_status`, migration `0014`) à chaque changement et relu à la première connexion : un utilisateur `dnd` qui se reconnecte redevient `dnd`, un utilisateur `offline` (invisible) reste invisible, y compris après un redémarrage du serveur. Les autres membres voient `offline` tant qu’aucune connexion n’est ouverte ; `PRESENCE_UPDATE` est diffusé à la première connexion, à chaque changement et à la fermeture de la dernière connexion. Il part vers chaque guilde de l’utilisateur et, avec `guild_id: null`, vers chacun de ses amis.

Depuis J26, l’opcode 3 accepte aussi le statut personnalisé et les activités ; tous ses champs sont facultatifs, au moins un est requis :

```json
{ "op": 3, "d": {
  "status": "dnd",
  "custom_status": { "text": "En raid", "emoji": "🎮", "expires_at": 1795500000 },
  "activities": [
    { "kind": "playing", "name": "Elden Ring", "started_at": 1795474000000, "app_icon_hint": "game" },
    { "kind": "listening", "name": "Spotify", "details": "Song 2", "state": "Blur",
      "started_at": 1795474170000, "ends_at": 1795474292000, "app_icon_hint": "spotify" }
  ],
  "activities_in_guilds": true
} }
```

- `custom_status` : `text` (128 caractères au plus, une ligne), `emoji` (32 caractères au plus, sans espace), `expires_at` (secondes Unix, dans le futur et à sept jours au plus) ; `null` efface le statut. Il est enregistré en base (`users.custom_status_text`, `custom_status_emoji`, `custom_status_expires_at`, migration `0025`) et recopié dans l’ancien `User.custom_status` (texte seul). Une boucle du serveur (toutes les 15 s, avec les messages éphémères) efface les statuts échus et annonce `PRESENCE_UPDATE` et `USER_UPDATE` ; un statut échu n’est de toute façon plus jamais servi.
- `activities` : deux au plus par session de connexion (la session d’authentification : toutes les connexions ouvertes avec le même jeton la partagent) ; `kind` vaut `playing`, `listening`, `watching`, `streaming` ou `custom` ; `name` (1 à 128 caractères), `details` et `state` (128 au plus) ; `started_at` et `ends_at` en millisecondes Unix, récents (sept jours au plus dans le passé), `ends_at` après `started_at` et à 24 heures au plus ; `app_icon_hint`, une étiquette `[a-z0-9_-]{1,32}`, jamais une adresse. Une liste qui sort de ces bornes est refusée entière (journal du serveur, aucune réponse). Les activités restent en mémoire dans le registre de présence, jamais en base, et disparaissent avec la dernière connexion de leur session : un client les renvoie après `READY` et `RESUMED`.
- `activities_in_guilds` (faux par défaut) : sans lui, les activités de la session ne partent que vers les amis ; avec lui, aussi vers les guildes. Un client qui ne partage pas son activité n’envoie rien ; le serveur ne retient pas d’activité d’un utilisateur Invisible, efface celles de toutes ses sessions quand il le devient et ne les rend pas à son retour.
- Débit : une trame qui ne porte que des activités a son propre seau (12 par 10 s, partagé avec `PUT /users/@me/status`) ; les autres gardent 5 par 10 s. Une trame refusée par le débit est ignorée : le client regroupe ses envois (1,5 s) pour que le dernier état parte toujours.

`PRESENCE_UPDATE` porte l’état complet : `status`, `custom_status` (absent s’il n’y en a pas) et `activities` (absent si la liste est vide). Un utilisateur Invisible ou déconnecté apparaît `offline`, sans statut personnalisé ni activité. La trame d’une guilde ne porte que les activités partagées sur les serveurs ; celle d’un ami (`guild_id: null`) les porte toutes, et part après les trames de guilde. Depuis J26, l’utilisateur reçoit aussi sa propre trame (`guild_id: null`, vue complète, même Invisible) après chaque changement, sauf à sa première connexion.

## Voix

Le gateway porte l’état vocal de chaque membre et, en mode pair-à-pair seulement, la signalisation WebRTC entre navigateurs. En mode `sfu` (cas général quand `rcord-voice` est configuré), l’offre et la réponse SDP passent par `POST /api/v1/voice/sfu` et le média par le SFU : voir `voice.md`.

1. `POST /api/v1/voice/join` inscrit l’utilisateur dans le salon et renvoie `mode` et `participants`, les membres déjà présents qui ont une connexion gateway ouverte.
2. En mode `p2p`, dans chaque paire de participants, seul celui dont l’identifiant est le plus petit appelle l’autre : à son arrivée pour les membres déjà présents d’identifiant plus grand, puis à chaque arrivée d’un membre d’identifiant plus grand (son `VOICE_STATE_UPDATE` d’entrée dans le salon). Il envoie un `Voice Signal` `{ "user_id": <destinataire>, "kind": "offer", "sdp": … }` ; le destinataire répond par `kind: "answer"`, et les deux côtés s’échangent leurs candidats ICE avec `kind: "candidate"` (`candidate`, `sdp_mid`, `sdp_mline_index`). Une nouvelle offre du même pair remplace la connexion précédente. Sans connexion établie au bout de 6 secondes, l’appelant rappelle, cinq fois au plus. Cette règle évite que deux membres entrés en même temps (par exemple au passage d’un salon de `sfu` à `p2p`) ne remplacent chacun la connexion de l’autre.
3. Le serveur ne relaie un signal que si l’émetteur et le destinataire sont inscrits dans le même salon vocal ; il arrive au destinataire seul, en `VOICE_SIGNAL`, avec l’identifiant de l’émetteur dans `user_id`. Sont ignorés sans réponse : un signal vers soi-même, un `sdp` vide ou de plus de 32 Kio, un candidat de plus de 2 Kio, et tout signal au-delà de 600 par 10 secondes.
4. `Voice State Update` avec le `channel_id` du salon courant publie `self_mute`, `self_deaf`, `self_stream` (partage d’écran en cours) et `self_video` (caméra allumée) ; un drapeau absent vaut `false`, le client envoie donc toujours les quatre. Activer `self_stream` ou `self_video` exige `STREAM` dans le salon : sans elle, le drapeau garde sa valeur précédente sans erreur (la route `PATCH /api/v1/voice/state` répond, elle, 403) ; avec `channel_id: null` il quitte le salon, comme `POST /api/v1/voice/leave`. 30 mises à jour au plus par 10 secondes. En mode `sfu`, le serveur transmet aussitôt l’état combiné (`self_*` ou `server_*`) au SFU. Depuis J24, `whisper_targets` facultatif (absent : inchangé ; `[]` : parole vers tous) règle le chuchotement ciblé, avec les mêmes contrôles que `PATCH /voice/state` ; un refus est ignoré sans réponse.
5. L’état vocal est retiré quand la dernière connexion gateway de l’utilisateur se ferme ; un client qui se reconnecte doit refaire `POST /voice/join`. Un état créé sans aucune connexion gateway est retiré au bout de 60 à 90 secondes.
6. `Voice Speaking` `{ "speaking": true | false }` signale que l’utilisateur parle ou se tait ; le serveur le rediffuse à la guilde en `VOICE_SPEAKING`, sauf pendant un chuchotement (J24) où il ne part qu’aux cibles de l’émetteur encore présentes dans le salon. Il est ignoré hors d’un salon vocal, pour `speaking: true` quand `self_mute` ou `server_mute` est actif, et au-delà de 60 par 10 secondes. Depuis J4, la vidéo de l’écran et de la caméra passe par le SFU, sur abonnement (voir `voice.md`, section « Vidéo ») ; `self_stream` et `self_video` en annoncent l’existence.
7. L’état vocal est aussi retiré quand le salon vocal est supprimé, quand le membre quitte la guilde, en est expulsé ou banni, quand il est exclu temporairement, quand la guilde est supprimée, quand un modérateur le déconnecte, quand son compte est désactivé ou supprimé, et quand il perd `VIEW_CHANNEL` ou `CONNECT` dans le salon. La guilde reçoit alors `VOICE_STATE_UPDATE` avec `channel_id: null`, sauf à la suppression de la guilde où `GUILD_DELETE` suffit. Dans tous les cas la session SFU est fermée.
8. Un modérateur qui déplace un membre provoque un `VOICE_STATE_UPDATE` portant le nouveau `channel_id` ; le client visé doit alors rejoindre ce salon (`POST /voice/join` puis une offre au SFU).
9. `VOICE_MODE_UPDATE` annonce qu’un salon change de mode, aujourd’hui seulement de `sfu` vers `p2p` quand le SFU devient injoignable. Les membres du salon refont `POST /voice/join`.
10. Appels privés (J10) : un message privé accueille un appel comme un salon vocal, son identifiant tenant lieu de `channel_id` (voir `voice.md`, « Appels privés »). L’opcode 4 accepte `{ "dm_id", self_mute, self_deaf, self_stream, self_video }` à la place de `guild_id` et `channel_id` ; `self_stream` et `self_video` y sont toujours permis, mais un destinataire bloqué dans un message privé 1 à 1 est ignoré. `VOICE_STATE_UPDATE`, `VOICE_MODE_UPDATE`, `VOICE_SPEAKING` et `VOICE_SIGNAL` d’un appel privé portent `guild_id: null` et `dm_id`, et ne partent qu’aux destinataires du message privé. Quand un membre passe d’un appel privé à un salon de guilde (ou l’inverse, ou d’un appel privé à un autre), le départ (`channel_id: null`) part à l’ancienne audience avant l’arrivée dans la nouvelle.

Le maillage pair-à-pair convient aux petits salons : chaque participant ouvre une connexion vers chacun des autres.

## Événements dispatch

Un événement de guilde n’est envoyé qu’aux connexions identifiées dont l’utilisateur est membre de cette guilde (appartenance mise en cache 30 secondes par connexion). Un événement de salon — `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `MESSAGE_DELETE_BULK`, `TYPING_START` (dans un salon), `REACTION_ADD`, `REACTION_REMOVE`, `CHANNEL_PINS_UPDATE`, `POLL_VOTE_UPDATE` (J13) — n’est en plus envoyé qu’aux membres qui ont `VIEW_CHANNEL` dans ce salon, calculé comme pour l’API REST. Le résultat est gardé par connexion et oublié à chaque `GUILD_UPDATE`, `GUILD_MEMBER_UPDATE`, `GUILD_ROLE_UPDATE`, `GUILD_ROLE_DELETE`, `CHANNEL_DELETE`, `CHANNEL_OVERWRITE_UPDATE`, `CHANNEL_OVERWRITE_DELETE` ou, depuis J19, `CHANNEL_PERMISSIONS_SYNC`, et au plus tard après 30 secondes : un changement de permission vaut pour les événements qui le suivent. `GUILD_CREATE`, `VOICE_SIGNAL`, `FRIEND_UPDATE`, `MESSAGE_ACK`, `GUILD_BAN_ADD`, `GUILD_BAN_REMOVE`, `AUDIT_LOG_ENTRY_CREATE` et tous les événements `DM_*` ne sont envoyés qu’aux connexions de leurs destinataires, calculés par le serveur au moment de l’envoi (pour les trois de modération : les membres qui détiennent alors la permission). Un membre qui quitte une guilde cesse d’en recevoir les événements dès son `GUILD_DELETE`, sans attendre l’expiration du cache.

| Événement | Destinataires | Charge utile |
| --- | --- | --- |
| `READY` | la connexion | `session_id`, `resume_gateway_url`, `user` (`id`, `username`, `is_instance_admin` et, depuis J7, `status` : présence choisie par l’utilisateur, `online` par défaut, `dnd` s’il a choisi « Ne pas déranger », `offline` s’il a choisi « Invisible » ; enregistrée en base depuis la migration `0014`, elle survit au redémarrage du serveur), `guilds`, `channels` (tous les salons de ces guildes), `presences` (membres visibles et connectés, par guilde ; depuis J26, aussi les amis visibles et connectés avec `guild_id: null`, et chaque entrée porte `custom_status` et `activities` selon les règles de `PRESENCE_UPDATE`), `voice_states`, `read_states` (un état de lecture par salon textuel visible et par message privé, voir `rest-api.md`), `settings` (depuis J7 : préférences d’interface et réglages de notifications, forme de `GET /users/@me/settings`), `calls` (depuis J10 : appels en cours dans les messages privés de l’utilisateur, forme de `CALL_UPDATE`), `emojis` (depuis J12 : tous les emojis personnalisés des guildes de l’utilisateur, forme de `GET /guilds/{id}/emojis`), `bookmarks` (depuis J13 : clés `{ id, message_id, attachment_id }` des signets de l’utilisateur, 1 000 au plus, du plus récent au plus ancien) ; depuis J10, `voice_states` comprend aussi les participants de ces appels |
| `RESUMED` | la connexion | objet vide |
| `GUILD_CREATE` | l’utilisateur qui crée ou rejoint la guilde | `guild` (`id`, `name`, `owner_id`, `icon_url`, `banner_url`), `channels`, `presences` (membres déjà présents, visibles et connectés, même forme que dans `READY`), `voice_states` (membres déjà dans un salon vocal de la guilde, même forme que `VOICE_STATE_UPDATE`), `emojis` (J12 : emojis de la guilde) |
| `GUILD_UPDATE` | guilde | `id`, `name`, `owner_id`, `icon_url`, `banner_url` : nom, icône ou bannière modifiés (envoi de fichier depuis J12), propriété transférée |
| `GUILD_EMOJIS_UPDATE` (J12) | guilde | `guild_id`, `emojis` (liste complète des emojis de la guilde après un ajout ou une suppression) |
| `GUILD_MEMBER_PROFILE_UPDATE` (J12) | guilde | profil de serveur complet du membre : `guild_id`, `user_id`, `nick`, `avatar_url`, `bio`, `accent_color` |
| `GUILD_DELETE` | tous les membres quand la guilde est supprimée ; le seul membre concerné quand il la quitte, en est expulsé ou banni, ou supprime son compte | `id` |
| `GUILD_MEMBER_ADD` | guilde | `guild_id`, `user` (profil complet), `status` (présence visible du nouveau membre) |
| `GUILD_MEMBER_REMOVE` | guilde, sans le membre parti | `guild_id`, `user_id` ; envoyé aussi pour une expulsion, un bannissement ou une suppression de compte |
| `GUILD_MEMBER_UPDATE` | guilde | état complet du membre : `guild_id`, `user_id`, `role_ids` (liste complète de ses rôles) et `communication_disabled_until` (secondes Unix, présent seulement pendant une exclusion temporaire) ; envoyé après une attribution ou un retrait de rôle, une exclusion ou sa levée |
| `GUILD_BAN_ADD`, `GUILD_BAN_REMOVE` | membres qui ont `BAN_MEMBERS` | `guild_id`, `user` (profil complet du banni) |
| `AUDIT_LOG_ENTRY_CREATE` | membres qui ont `VIEW_AUDIT_LOG` | l’entrée complète : `id`, `guild_id`, `actor_id`, `target_id`, `action_type`, `changes`, `reason`, `created_at` (voir `rest-api.md`, « Journal d’audit ») |
| `GUILD_ROLE_CREATE`, `GUILD_ROLE_UPDATE` | guilde | `id`, `guild_id`, `name`, `permissions`, `position`, `color`, `hoist` et, depuis J20, `mentionable` |
| `GUILD_ROLE_DELETE` | guilde | `guild_id`, `role_id` |
| `CHANNEL_CREATE`, `CHANNEL_UPDATE` | guilde | `id`, `guild_id`, `name`, `kind`, `parent_id`, `position` et, depuis J19, `topic`, `slowmode_secs`, `user_limit` ; `topic` y est toujours vide |
| `CHANNEL_UPDATE` (J19, second envoi) | membres qui ont `VIEW_CHANNEL` dans le salon, seulement quand le salon a un sujet | le salon complet, `topic` compris |
| `CHANNEL_DELETE` | guilde | `id`, `guild_id` |
| `CHANNEL_OVERWRITE_UPDATE` | guilde | `guild_id`, `channel_id`, `target_id`, `target_kind`, `allow`, `deny` |
| `CHANNEL_OVERWRITE_DELETE` | guilde | `guild_id`, `channel_id`, `target_id` |
| `CHANNEL_PERMISSIONS_SYNC` (J19) | guilde | `guild_id`, `channel_id` : les permissions du salon ont changé en bloc (réglages propres supprimés par `POST /channels/{id}/sync-permissions`, ou salon changé de catégorie) ; le client relit `GET /guilds/{id}/overwrites` et ses propres permissions |
| `USER_UPDATE` | l’utilisateur, les membres de ses guildes, ses amis | profil complet : `id`, `username`, `display_name`, `avatar_url`, `banner_url`, `bio`, `custom_status` |
| `USER_SETTINGS_UPDATE` | toutes les connexions de l’utilisateur, et elles seules | état complet des réglages après un `PATCH /users/@me/settings` : `ui` et `notifications` (forme de `GET /users/@me/settings`) ; le client remplace ses réglages par cette charge |
| `MESSAGE_CREATE` | membres qui voient le salon | le message complet : `id`, `channel_id`, `guild_id`, `author_id`, `content` (forme canonique), `reply_to`, `attachments` (avec leurs URL signées), `mentions` (utilisateurs), `mention_roles`, `mention_everyone`, `poll` (J13, seulement si le message porte un sondage), `embeds` (J18, seulement les aperçus de liens déjà en cache) |
| `MESSAGE_UPDATE` | membres qui voient le salon | `id`, `channel_id`, `guild_id`, `content`, `mentions`, `mention_roles`, `mention_everyone` et, depuis J18, `edited`, `embeds` (liste complète, vide comprise), `embeds_suppressed` (seulement à `true`) |
| `MESSAGE_DELETE` | membres qui voient le salon | `id`, `channel_id`, `guild_id` et, depuis J20, `thread_id` pour un message de fil |
| `MESSAGE_DELETE_BULK` | membres qui voient le salon ; destinataires pour un message privé | `ids` (messages supprimés), `channel_id`, `guild_id` ; émis par la suppression en masse, par la purge d’un bannissement et, depuis J9, par la purge des durées de conservation, un par salon touché (au plus 500 identifiants par événement). Pour des messages privés expirés, la charge est `{ ids, dm_id }` sans `channel_id` ni `guild_id`, envoyée aux destinataires de la conversation |
| `TYPING_START` | membres qui voient le salon ; dans un message privé, les autres destinataires | `channel_id`, `guild_id` (`null` pour un message privé), `user_id` |
| `MESSAGE_ACK` | toutes les connexions de l’utilisateur qui vient de marquer un salon ou un message privé comme lu | un état de lecture : `channel_id`, `guild_id`, `last_read_message_id`, `last_message_id`, `mention_count`, `unread_count` |
| `PRESENCE_UPDATE` | guilde, amis, depuis J26 l’utilisateur lui-même | `user_id`, `guild_id` (`null` pour un ami ou pour soi), `status` ; depuis J26 `custom_status` (`text`, `emoji`, `expires_at`) et `activities`, absents quand ils sont vides |
| `VOICE_STATE_UPDATE` | guilde ; destinataires du message privé pour un appel privé | `guild_id` (`null` pour un appel privé), `dm_id` (appel privé seulement), `channel_id` (`null` = a quitté ; l’identifiant du message privé pour un appel privé), `user_id`, `self_mute`, `self_deaf`, `self_stream`, `self_video`, `server_mute`, `server_deaf`, `occupied_since` (J16 : heure Unix en millisecondes depuis laquelle le salon, ou l’appel, est occupé sans interruption ; absente d’un départ ; la même pour tous ses participants, reprise dans `READY.voice_states` et `GUILD_CREATE.voice_states`, remise à l’heure courante quand le salon se vide puis se remplit) ; `self_stream` et `self_video` repassent à `false` quand le membre change de salon ou perd `STREAM` |
| `VOICE_MODE_UPDATE` | guilde ; destinataires pour un appel privé | `guild_id`, `channel_id`, `dm_id` (appel privé), `mode` (`sfu` ou `p2p`) |
| `VOICE_SPEAKING` | guilde ; destinataires pour un appel privé ; seulement les cibles quand l’émetteur chuchote (J24) | `guild_id`, `channel_id`, `dm_id` (appel privé), `user_id`, `speaking` ; au début et à chaque changement d’un chuchotement, un `speaking: false` de l’émetteur part vers tout le salon |
| `VOICE_WHISPER_UPDATE` (J24) | l’émetteur et ses cibles seulement, jamais les autres participants | `guild_id`, `channel_id`, `dm_id` (appel privé), `user_id` (l’émetteur), `targets` : la liste complète pour l’émetteur, `[destinataire]` pour une cible, `[]` pour une cible retirée et pour tous quand le chuchotement s’arrête (y compris au départ, au déplacement ou à une nouvelle jonction de l’émetteur) ; une cible qui rejoint le salon où on lui chuchote le reçoit de nouveau |
| `VOICE_SOUNDBOARD` (J11) | guilde ; destinataires pour un appel privé | `guild_id`, `channel_id`, `dm_id` (appel privé), `user_id`, `sound_id` (son de serveur) ou `builtin` (son intégré), `name`, `emoji`, `duration_ms` : un participant joue un son, l’interface affiche un badge animé sur son avatar pendant la durée du son |
| `CALL_RINGING` | chaque destinataire du message privé | état complet de l’appel qui vient de s’ouvrir ou de resonner : `dm_id`, `caller_id`, `ringing` (destinataires qui sonnent), `participants` (`user_id`, `self_mute`, `self_deaf`, `self_stream`, `self_video`) ; le client ne fait sonner que si son identifiant figure dans `ringing` |
| `CALL_UPDATE` | chaque destinataire | même forme que `CALL_RINGING`, après une arrivée, un départ, un changement de drapeaux, un refus ou la fin de la sonnerie |
| `CALL_ENDED` | chaque destinataire | `dm_id`, `reason` (`left`, `unanswered`, `declined`, `blocked`) |
| `REACTION_ADD`, `REACTION_REMOVE` | membres qui voient le salon | `guild_id`, `channel_id`, `message_id`, `user_id`, `emoji` |
| `CHANNEL_PINS_UPDATE` | membres qui voient le salon | `guild_id`, `channel_id`, `message_id`, `pinned` |
| `FRIEND_UPDATE` | chaque utilisateur concerné | `user` (l’autre utilisateur), `kind` (`null` = relation supprimée), `status` pour un ami |
| `DM_MESSAGE_CREATE` | chaque destinataire du salon privé | `channel` (`id`, `is_group`, `name`, `recipients`), `message` (le message privé complet : `id`, `dm_id`, `author_id`, `content`, `edited`, `reply_to`, `pinned`, `reactions`, `attachments`, `mentions`, `mention_roles`, `mention_everyone`, `poll` depuis J13) |
| `DM_MESSAGE_UPDATE` | chaque destinataire | `id`, `dm_id`, `content`, `mentions`, `mention_everyone` et, depuis J18, `edited`, `embeds`, `embeds_suppressed` |
| `DM_MESSAGE_DELETE` | chaque destinataire | `id`, `dm_id` |
| `DM_REACTION_ADD`, `DM_REACTION_REMOVE` | chaque destinataire | `dm_id`, `message_id`, `user_id`, `emoji` |
| `DM_PINS_UPDATE` | chaque destinataire | `dm_id`, `message_id`, `pinned` |
| `POLL_VOTE_UPDATE` (J13) | salon (avec `VIEW_CHANNEL`) ou chaque destinataire du message privé | `message_id`, `guild_id`, `channel_id` (salon) ou `dm_id` (message privé, les deux autres à `null`), `user_id` (le votant), `answer_ids` (son nouveau choix, vide s’il retire son vote), `tallies` (`[{ answer_id, votes }]` pour toutes les réponses), `voters` ; le client met à jour les compteurs et, si `user_id` est le sien, `me_voted` |
| `BOOKMARK_CREATE` (J13) | les connexions de l’utilisateur | le signet complet, forme de `POST /users/@me/bookmarks` |
| `BOOKMARK_DELETE` (J13) | les connexions de l’utilisateur | `id`, `message_id`, `attachment_id` |
| `THREAD_CREATE`, `THREAD_UPDATE` (J20) | membres qui voient le salon du fil | le fil complet : `id`, `guild_id`, `parent_channel_id`, `starter_message_id`, `creator_id`, `name`, `archived`, `message_count`, `last_message_id`, `created_at` ; `THREAD_UPDATE` suit un renommage, un archivage et chaque message envoyé ou supprimé dans le fil |
| `GUILD_EVENT_CREATE`, `GUILD_EVENT_UPDATE` (J20) | guilde | l’événement complet (forme de `GET /guilds/{id}/events`), `interested` toujours à `false` : le client garde sa propre marque |
| `GUILD_EVENT_DELETE` (J20) | guilde | `guild_id`, `id` |
| `GUILD_EVENT_USER_ADD`, `GUILD_EVENT_USER_REMOVE` (J20) | guilde | `guild_id`, `event_id`, `user_id`, `interested_count` |
| `DM_UPDATE` (J20) | chaque destinataire du groupe, nouveau membre compris | la conversation complète : `id`, `is_group`, `name`, `recipients`, `owner_id`, `icon_url` |
| `DM_DELETE` (J20) | le membre retiré du groupe ou qui vient de le quitter | `id` |
| `CLOSE_FRIENDS_UPDATE` (J22) | les connexions de l’utilisateur dont la liste a changé, et lui seul | `close_friends` : la liste complète des identifiants de ses amis proches (après un ajout, un retrait, un ami retiré ou bloqué, ou la suppression du compte d’un ami proche) |
| `REMINDER_CREATE` (J23) | les connexions du propriétaire du rappel | le rappel complet, avec `preview` (forme de `POST /users/@me/reminders`) |
| `REMINDER_DELETE` (J23) | les connexions du propriétaire du rappel | `id`, `message_id` |
| `REMINDER_TRIGGERED` (J23) | les connexions du propriétaire du rappel | le rappel échu, `fired: true`, sans `preview` (l’accès au message a pu changer depuis la création) |
| `VOICE_SIGNAL` | le pair visé | `guild_id` (`null` pour un appel privé), `channel_id`, `dm_id` (appel privé), `user_id` (émetteur), `kind`, puis `sdp` ou `candidate`, `sdp_mid`, `sdp_mline_index` |

Précisions :

- Depuis J26, `READY.user` porte aussi `custom_status` et `activities` de l’utilisateur (sa vue complète, même Invisible). Quand un ami accepte une demande, il reçoit après `FRIEND_UPDATE` un `PRESENCE_UPDATE` de son nouvel ami si celui-ci a un statut personnalisé ou une activité ; un nouveau membre d’une guilde est suivi de même d’un `PRESENCE_UPDATE` vers la guilde.
- Depuis J23, `MESSAGE_CREATE` porte `silent: true` pour un message silencieux et `expires_at` (secondes Unix) pour un message éphémère ; `DM_MESSAGE_CREATE` les porte dans `message`. Un client ne joue aucun son ni notification pour un message silencieux, mais compte ses non-lus et ses mentions. `MESSAGE_DELETE_BULK` annonce aussi l’expiration des messages éphémères (boucle de 15 s), dans les salons comme dans les conversations privées. `READY` porte `reminders` ; un client qui reçoit `MESSAGE_DELETE`, `DM_MESSAGE_DELETE` ou `MESSAGE_DELETE_BULK` oublie les rappels de ces messages (le serveur les a supprimés sans autre événement).
- Depuis J22, `READY` porte `close_friends` (identifiants des amis proches de l’utilisateur, du plus ancien ajout au plus récent) et `settings.ui.dnd_allow_close_friends` ; `CLOSE_FRIENDS_UPDATE` remplace la liste entière : l’appliquer deux fois est sans effet. L’interface ne joue aucun effet sonore pendant 1,5 s après `READY`, pour qu’une reconnexion ou un rechargement ne rejoue pas les arrivées des participants déjà présents.
- Depuis J20, `MESSAGE_CREATE` porte `thread_id` pour un message de fil : un client ne l’ajoute pas à l’historique du salon et ne compte ni non-lu ni mention. `DM_MESSAGE_CREATE` porte `owner_id` et `icon_url` dans `channel`. `READY` porte `dm_privacy` et `friend_request_privacy` dans `settings.ui`.
- Les marques d’intérêt et le statut d’un événement de serveur qui change avec l’heure (début, fin) ne donnent lieu à aucun envoi : le client recalcule le statut à partir de `starts_at` et `ends_at`.
- Un réordonnancement (`PATCH /guilds/{id}/channels`) émet un `CHANNEL_UPDATE` par salon réellement déplacé, dans l’ordre de la requête.
- Depuis J19, le sujet d’un salon ne part jamais vers un membre qui ne voit pas ce salon : le `CHANNEL_UPDATE` de guilde porte un `topic` vide, et un second `CHANNEL_UPDATE`, limité aux membres qui ont `VIEW_CHANNEL`, porte le salon complet. Un client applique les deux dans l’ordre. Un membre qui gagne ensuite l’accès relit la liste des salons (l’interface le fait à chaque `CHANNEL_OVERWRITE_*` et `CHANNEL_PERMISSIONS_SYNC`).
- `POST /guilds/{id}/ack` (J19) émet un `MESSAGE_ACK` par salon dont l’état de lecture a changé, vers toutes les connexions de l’appelant ; il n’existe pas d’événement d’acquittement de guilde.
- Depuis J18, `MESSAGE_UPDATE` et `DM_MESSAGE_UPDATE` servent aussi quand seuls les aperçus de liens changent (aperçu résolu en tâche de fond, aperçus masqués ou rétablis) : `content` et les mentions sont alors ceux du message tel qu’il est, et `edited` dit si le message a réellement été modifié. Un client ne doit donc plus marquer « modifié » tout message qui reçoit cet événement : il recopie `edited` (absent, venant d’un serveur plus ancien, il vaut `true`) et remplace sa liste `embeds` quand le champ est présent.
- La suppression d’une catégorie n’émet que son `CHANNEL_DELETE` : ses salons repassent à `parent_id: null` et le client doit l’appliquer lui-même.
- Le rôle « tout le monde » est un rôle comme les autres dans ces événements ; son `id` est égal à son `guild_id`. Un changement de ses permissions arrive en `GUILD_ROLE_UPDATE`.
- Les URL signées contenues dans `MESSAGE_CREATE` et `DM_MESSAGE_CREATE` sont celles que renverrait l’API REST au même instant : elles expirent de la même façon, et un événement rejoué par `Resume` peut donc porter un lien périmé, à rafraîchir par la route `…/attachments` du message.
- `MESSAGE_CREATE` ne dit pas à chaque destinataire s’il est personnellement mentionné : le client le déduit de `mentions`, de `mention_roles` croisé avec ses rôles, et de `mention_everyone`. Les compteurs exacts sont ceux de `GET /read-states`.
- L’auteur d’un message ne reçoit pas de `MESSAGE_ACK` pour l’avancée de son propre état de lecture : le client l’applique de lui-même sur le `MESSAGE_CREATE` ou le `DM_MESSAGE_CREATE` dont il est l’auteur.
- Un événement peut arriver en double à un même client (`USER_UPDATE` part vers chaque guilde commune et vers les amis ; l’auteur d’un changement reçoit aussi la réponse REST). Chaque charge utile décrit un état complet : l’appliquer deux fois est sans effet.

Ce que les clients du dépôt appliquent : l’interface web (`store.ts`) traite tous les événements ci-dessus. `rcord-client-core` ne tient que les guildes, les salons, les messages, le profil de l’utilisateur connecté et, depuis J7, ses réglages et son statut : il applique `READY` (dont `settings` et `user.status`), `GUILD_CREATE`, `GUILD_UPDATE`, `GUILD_DELETE`, `CHANNEL_CREATE`, `CHANNEL_UPDATE`, `CHANNEL_DELETE`, `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `USER_UPDATE` (pour soi) et `USER_SETTINGS_UPDATE`, et ignore les événements de membres, de rôles, de réglages de salon, d’écriture, de lecture et de messages privés faute de liste correspondante.
