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
| 14 | Whiteboard Op (J30) | C → S (`channel_id`, `op`, `seq` facultatif) : opération de tableau blanc, voir « Tableau blanc » |
| 15 | Activity Action (J52) | C → S (`session_id`, `payload`) : action d’un joueur relayée aux participants de la session, voir « Activités » |
| 16 | Activity State Patch (J52) | C → S (`session_id`, `set`, `unset`) : état partagé publié par l’hôte de la session |
| 17 | Voice MLS Key Package (J62a) | C → S (`key_package`) : paquet de clés MLS de la session vocale, voir [voice-e2ee.md](voice-e2ee.md) |
| 18 | Voice MLS Commit (J62a) | C → S (`epoch`, `commit`, `welcome` facultatif) : Commit du lot de l’époque par l’engageur désigné |
| 19 | Voice MLS Group Info (J62a) | C → S (`group_id`, `group_info`, `ratchet_tree`) : réponse du fondateur d’un groupe |
| 20 | Voice MLS Failure (J62a) | C → S (`group_id`, `epoch`) : signale un Commit ou un Welcome de cette époque que le client n’a pas pu traiter |
| 21 | Voice MLS Withdraw (J62b) | C → S (sans charge) : le module de l’appareil s’est arrêté, son paquet de clés est retiré |

Trame JSON : `{ "op", "d", "s", "t" }`. `s` est le numéro de séquence de la session : chaque `Dispatch` envoyé au client porte le suivant, à partir de 1 pour `READY`.

## Identifiants

Tous les identifiants (`id`, `guild_id`, `channel_id`, `user_id`, `message_id`, `role_id`, `target_id`, listes `role_ids`…) sont des snowflakes de 64 bits écrits en **chaînes décimales**, par exemple `"114677123456789012"`. Ils dépassent 2^53 et ne tiennent donc pas dans un `Number` JavaScript. Le serveur émet toujours des chaînes ; en entrée il accepte une chaîne décimale ou un entier JSON non signé. Les masques de permissions (`permissions`, `allow`, `deny`), les positions et les numéros de séquence restent des nombres.

## Cycle de session

0. Ouverture (J15) : `GET /gateway` en `wss://` derrière le proxy (`ws://` seulement vers `localhost` ou `127.0.0.1`), l’adresse se déduisant de celle de l’API. Une requête en clair venue d’une autre machine reçoit 403 (`code` 40030) ; un en-tête `Origin` présent doit être une origine admise (`RCORD_ALLOWED_ORIGINS`, ou en son absence `localhost`, `127.0.0.1`, `[::1]` et les origines de l’application de bureau) ou désigner le même hôte et le même port que l’en-tête `Host`, sinon 403 avant l’ouverture. Un client natif, qui n’envoie pas d’`Origin`, n’est pas concerné.
1. Le serveur envoie `Hello` dès l’ouverture, avec `heartbeat_interval` en millisecondes (`RCORD_GATEWAY_HEARTBEAT_MS`, 45 000 par défaut).
2. Le client doit envoyer `Identify` (ou `Resume`) avec un jeton de session valide dans les 3 secondes. Sans cela, ou avec un jeton inconnu, révoqué ou expiré, le serveur envoie `Invalid Session` (`d: false`) puis ferme la connexion. Un `Heartbeat` ne prolonge pas ce délai.
3. Après `READY`, le serveur revérifie le jeton toutes les 30 secondes, avec les droits du vocal (voir `voice.md`) : une déconnexion (`POST /auth/logout`) ou une expiration ferme le socket avec `Invalid Session`. Une base qui ne répond pas ne vaut pas une révocation : le serveur réessaie, toutes les 10 secondes au plus, et ne ferme la connexion (code `1013`, sans `Invalid Session`) qu’après 90 secondes et trois échecs au moins depuis la dernière lecture réussie (la place vocale est alors suspendue, pas perdue : voir `voice.md`) ; un `Identify` ou un `Resume` que la base empêche de vérifier est fermé de la même façon. Le client garde sa session et se reconnecte seul. Une révocation faite par une route du serveur reste immédiate, base lisible ou non. Il le revérifie aussi aussitôt quand des sessions de l’utilisateur sont révoquées par une autre route (changement de mot de passe, révocation d’une session par `DELETE /auth/sessions/{id}` ou de toutes les autres par `DELETE /auth/sessions`, activation ou désactivation de la double authentification, suppression du compte, désactivation, révocation ou réinitialisation par l’administrateur, et depuis J34 : onzième session qui révoque la plus ancienne, rejeu d’un jeton de rafraîchissement consommé qui révoque toute la session) : les connexions dont le jeton n’est plus valide reçoivent `Invalid Session` et sont fermées sans attendre, les autres continuent. Le signal interne qui déclenche ce contrôle (`SESSIONS_REVOKED`) n’est transmis au client ni en direct ni dans un rejeu de `Resume`, mais il consomme un numéro de séquence : un client peut voir un trou dans `s`, sans conséquence. Un compte désactivé ou supprimé n’a plus de jeton valide. Chaque vérification réussie met à jour la dernière activité de la session (`last_seen_at` de `GET /auth/sessions`), au plus une fois par minute. Le serveur ne compare que l’empreinte SHA-256 du jeton : le jeton lui-même n’est jamais écrit en base. Depuis J34, le jeton d’accès expire au bout de `RCORD_ACCESS_TOKEN_TTL_SECS` (une heure par défaut) : une connexion ouverte n’est pas coupée à l’échéance du jeton, mais un `Identify` ou un `Resume` avec un jeton expiré reçoit `Invalid Session` ; l’interface rafraîchit alors la session par `POST /auth/refresh` et rouvre le socket avec le nouveau jeton (au plus une fois par minute, sinon elle déconnecte).
4. `Heartbeat` reçoit toujours `Heartbeat ACK`. Une connexion qui passe deux intervalles sans envoyer de `Heartbeat` est fermée avec le code de fermeture WebSocket `4009`. Seul `Heartbeat` compte : les autres trames ne prolongent pas le délai. La session reste reprenable.
5. `Resume` rejoue dans l’ordre les `Dispatch` de séquence supérieure à `seq` que le serveur a déjà numérotés, puis envoie `RESUMED`. Un événement survenu juste avant la reprise peut arriver juste après `RESUMED`, avec les numéros suivants : aucun n’est perdu ni doublé, mais `RESUMED` ne veut pas dire que tout est arrivé. La session reste reprenable 120 secondes après la coupure et garde les 256 derniers événements ; au-delà, ou pour une session inconnue, le serveur répond `Invalid Session` sans fermer et le client doit refaire `Identify`. Huit sessions au plus par utilisateur.
6. Après un `Identify` qui suit une reprise refusée, le nouveau `READY` ne rejoue rien : le client doit recharger par l’API REST ce qu’il affiche (guildes, salons, membres, rôles, messages du salon ouvert, messages privés). L’interface web le fait d’elle-même.

Limites : une trame ou un message de plus de 64 Kio ferme la connexion ; `RCORD_MAX_WS_CONNECTIONS` connexions simultanées au plus (HTTP 503 au-delà) ; un envoi vers le client qui n’aboutit pas en 10 secondes ferme la connexion.

## Fermetures décidées par le serveur

| Cause | Ce que le client reçoit | Ce qu’il doit faire |
| --- | --- | --- |
| Deux intervalles sans `Heartbeat` | fermeture WebSocket, code `4009` | rouvrir une connexion et envoyer `Resume` |
| File d’envoi de la connexion pleine (256 trames en attente) | les trames déjà en file, puis `Reconnect` (opcode 7), puis fermeture avec le code `4010` | rouvrir une connexion et envoyer `Resume` ; les événements des 256 dernières séquences sont rejoués |
| Session en retard sur le flux d’événements du serveur | `Reconnect` (opcode 7), puis fermeture avec le code `4010` | rouvrir une connexion et envoyer `Resume` : il est accepté et répond par un `READY` frais (même `session_id`), puis `RESUMED` (J47d) |
| Session reprise par une autre connexion | `Reconnect`, puis fermeture avec le code `4010` | rien de plus : l’autre connexion a pris le relais |
| Jeton refusé | `Invalid Session` (`d: false`), puis fermeture | se reconnecter par `POST /auth/login` |
| Robot : trop de trames (J31) | fermeture `4008` | ralentir ; 120 trames par minute et par session |
| Robot : `Identify` trop rapprochés (J31) | fermeture `4013`, raison `reconnecting too fast, retry_after=<s>` | attendre le délai indiqué avant de se reconnecter |
| Robot : déjà deux sessions ouvertes (J31), ou parts connectées pour ce robot (J67b) | fermeture `4014` | fermer une session avant d’en ouvrir une autre |
| Robot : part refusée, remplacée, ou autre nombre de parts (J67b) | fermeture `4015`, `4016` ou `4017` | voir « Robots sur plusieurs connexions (J67b) » |
| Salle d’attente pleine : 8 sockets non identifiées par réseau (IPv4 ou /64), ou plafond global atteint (J47d) | 503 à la mise à niveau HTTP | réessayer plus tard |
| Pas d’`Identify` ni de `Resume` dans les 3 s, ou plus de 8 trames avant (J47d) | `Invalid Session` (`d: false`) puis fermeture, ou fermeture `4008` | s’identifier dès `Hello` |
| Instance pleine au moment de l’`Identify` (J47d) | fermeture `1013` | attendre avant de rouvrir |
| Compte humain : déjà 16 sockets gateway ouvertes (J47d) | fermeture `4014` | fermer un onglet ; l’interface attend 60 s avant de réessayer |
| Compte humain : plus de 1 200 trames en 10 s (J47d) | fermeture `4008` | ralentir |

Le flux d’événements du serveur est un tampon partagé de `RCORD_GATEWAY_EVENT_BUFFER` événements (1024 par défaut). Une session qui prend plus de retard que cela a perdu des événements : le serveur l’interrompt au lieu de continuer avec un trou, et son `Resume` repart d’un `READY` complet (J47d) qui remplace ce qui manque. Aucun événement n’est donc perdu en silence. Si la base ne permet pas de relire à ce moment les personnes ignorées et les demandes de messages, la session est fermée au lieu d’être gardée : son `Resume` reçoit `Invalid Session` et le client refait `Identify`. `GET /metrics` compte ces cas dans `gateway_sessions_lagged_total`, et les fermetures pour silence dans `gateway_heartbeat_timeouts_total`.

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

Depuis J46b, le serveur ajoute lui-même une activité « Spotify » (`kind: "listening"`, `name: "Spotify"`, `details` : titre, `state` : artistes, `started_at`, `ends_at`, `app_icon_hint: "spotify"`) quand l’utilisateur a relié Spotify et activé « Afficher Spotify comme statut » : elle passe en tête des activités, part vers les amis et les guildes (l’interrupteur vaut accord, indépendamment de `activities_in_guilds`), disparaît quand la musique s’arrête, à la désactivation, à la déconnexion du compte Spotify, quand l’utilisateur passe Invisible ou quitte le gateway. Elle est relevée toutes les 30 s et n’est republiée que si le titre change ou si sa position dérive de plus de 3 s.

`PRESENCE_UPDATE` porte l’état complet : `status`, `custom_status` (absent s’il n’y en a pas) et `activities` (absent si la liste est vide). Un utilisateur Invisible ou déconnecté apparaît `offline`, sans statut personnalisé ni activité. Le serveur n’envoie une trame à quelqu’un que si ce que cette personne voit a changé : se connecter, se déconnecter, changer de statut ou d’activité en étant Invisible ne produit aucune trame chez les autres, ni `PRESENCE_UPDATE` ni `USER_UPDATE`. Un ancien ami, ou une personne qui vient d’être bloquée, reçoit aussitôt la vue d’un membre du serveur commun, ou `offline` sans serveur commun : les activités réservées aux amis disparaissent. La trame d’une guilde ne porte que les activités partagées sur les serveurs ; celle d’un ami (`guild_id: null`) les porte toutes, et part après les trames de guilde. Depuis J26, l’utilisateur reçoit aussi sa propre trame (`guild_id: null`, vue complète, même Invisible) après chaque changement, sauf à sa première connexion.

## Voix

Le gateway porte l’état vocal de chaque membre et, en mode pair-à-pair seulement, la signalisation WebRTC entre navigateurs. En mode `sfu` (cas général quand `rcord-voice` est configuré), l’offre et la réponse SDP passent par `POST /api/v1/voice/sfu` et le média par le SFU : voir `voice.md`.

1. `POST /api/v1/voice/join` inscrit l’utilisateur dans le salon et renvoie `mode` et `participants`, les membres déjà présents qui ont une connexion gateway ouverte.
2. En mode `p2p`, dans chaque paire de participants, seul celui dont l’identifiant est le plus petit appelle l’autre : à son arrivée pour les membres déjà présents d’identifiant plus grand, puis à chaque arrivée d’un membre d’identifiant plus grand (son `VOICE_STATE_UPDATE` d’entrée dans le salon). Il envoie un `Voice Signal` `{ "user_id": <destinataire>, "kind": "offer", "sdp": … }` ; le destinataire répond par `kind: "answer"`, et les deux côtés s’échangent leurs candidats ICE avec `kind: "candidate"` (`candidate`, `sdp_mid`, `sdp_mline_index`). Une nouvelle offre du même pair remplace la connexion précédente. Sans connexion établie au bout de 6 secondes, l’appelant rappelle, cinq fois au plus. Cette règle évite que deux membres entrés en même temps (par exemple au passage d’un salon de `sfu` à `p2p`) ne remplacent chacun la connexion de l’autre.
3. Le serveur ne relaie un signal que si l’émetteur et le destinataire sont inscrits dans le même salon vocal, et si la connexion qui l’envoie appartient à l’appareil qui tient la place de l’émetteur ; il arrive au destinataire seul, en `VOICE_SIGNAL`, avec l’identifiant de l’émetteur dans `user_id`. Sont ignorés sans réponse : un signal vers soi-même, un `sdp` vide ou de plus de 32 Kio, un candidat de plus de 2 Kio, et tout signal au-delà de 600 par 10 secondes.
4. `Voice State Update` avec le `channel_id` du salon courant publie `self_mute`, `self_deaf`, `self_stream` (partage d’écran en cours) et `self_video` (caméra allumée) ; un drapeau absent vaut `false`, le client envoie donc toujours les quatre. `self_stream` et `self_video` ne comptent que depuis l’appareil qui tient la place : d’un autre appareil du compte, ils sont ignorés. Activer `self_stream` ou `self_video` exige `STREAM` dans le salon : sans elle, le drapeau garde sa valeur précédente sans erreur (la route `PATCH /api/v1/voice/state` répond, elle, 403) ; avec `channel_id: null` il quitte le salon, comme `POST /api/v1/voice/leave`. 30 mises à jour au plus par 10 secondes. En mode `sfu`, le serveur transmet aussitôt l’état combiné (`self_*` ou `server_*`) au SFU. Depuis J24, `whisper_targets` facultatif (absent : inchangé ; `[]` : parole vers tous) règle le chuchotement ciblé, avec les mêmes contrôles que `PATCH /voice/state` ; un refus est ignoré sans réponse.
5. L’état vocal est retiré quand la dernière connexion gateway de l’utilisateur se ferme ; un client qui se reconnecte doit refaire `POST /voice/join`, avec `returning: true` quand personne ne le lui a demandé. Le serveur garde pour cela un billet de retour, que seule une coupure donne et qu’efface toute fin décidée pour la personne, même absente (liste dans `voice.md`, « Revenir n’est pas entrer »). Un état créé sans aucune connexion gateway est retiré au bout de 60 à 90 secondes.
6. `Voice Speaking` `{ "speaking": true | false }` signale que l’utilisateur parle ou se tait ; le serveur le rediffuse en `VOICE_SPEAKING` à ceux qui voient le salon, sauf pendant un chuchotement (J24) où il ne part qu’aux cibles de l’émetteur encore présentes dans le salon. Il est ignoré hors d’un salon vocal, pour `speaking: true` quand `self_mute` ou `server_mute` est actif, et au-delà de 60 par 10 secondes. Depuis J4, la vidéo de l’écran et de la caméra passe par le SFU, sur abonnement (voir `voice.md`, section « Vidéo ») ; `self_stream` et `self_video` en annoncent l’existence.
7. L’état vocal est aussi retiré quand le salon vocal est supprimé, quand le membre quitte la guilde, en est expulsé ou banni, quand il est exclu temporairement, quand la guilde est supprimée, quand un modérateur le déconnecte, quand son compte est désactivé ou supprimé, et quand il perd `VIEW_CHANNEL` ou `CONNECT` dans le salon. Ceux qui voyaient la personne dans ce salon reçoivent alors `VOICE_STATE_UPDATE` avec `channel_id: null`, sauf à la suppression de la guilde où `GUILD_DELETE` suffit. Dans tous les cas la session SFU est fermée.
8. Un modérateur qui déplace un membre provoque un `VOICE_STATE_UPDATE` portant le nouveau `channel_id` ; le client visé doit alors rejoindre ce salon (`POST /voice/join` avec `returning: true`, puis une offre au SFU).
9. `VOICE_MODE_UPDATE` annonce qu’un salon change de mode, aujourd’hui seulement de `sfu` vers `p2p` quand le SFU devient injoignable. Les membres du salon refont `POST /voice/join` avec `returning: true`.
10. Appels privés (J10) : un message privé accueille un appel comme un salon vocal, son identifiant tenant lieu de `channel_id` (voir `voice.md`, « Appels privés »). L’opcode 4 accepte `{ "dm_id", self_mute, self_deaf, self_stream, self_video }` à la place de `guild_id` et `channel_id` ; `self_stream` et `self_video` y sont toujours permis, mais un destinataire bloqué dans un message privé 1 à 1 est ignoré. `VOICE_STATE_UPDATE`, `VOICE_MODE_UPDATE`, `VOICE_SPEAKING` et `VOICE_SIGNAL` d’un appel privé portent `guild_id: null` et `dm_id`, et ne partent qu’aux destinataires du message privé. Quand un membre passe d’un appel privé à un salon de guilde (ou l’inverse, ou d’un appel privé à un autre), le départ (`channel_id: null`) part à l’ancienne audience avant l’arrivée dans la nouvelle.

11. Voix prioritaire (J27) : `PATCH /api/v1/voice/state` avec `priority_speaking` (permission `PRIORITY_SPEAKER` dans le salon, salon de serveur, pas de mute serveur) ; `VOICE_STATE_UPDATE` porte alors `priority_speaking: true` (absent sinon). Le drapeau retombe au déplacement, au mute serveur et à la perte de la permission. Quand un participant prioritaire parle (`VOICE_SPEAKING`), chaque client baisse à 25 % les autres participants du salon, en 250 ms, et les rétablit quand il se tait ; l’intervenant prioritaire n’atténue rien chez lui. Le serveur ne touche pas au son. Un membre `server_mute` n’envoie aucune trame au SFU ni au relais, un membre `server_deaf` n’en reçoit aucune ; en pair-à-pair, ce sont les clients qui coupent leur micro et rendent muet le pair concerné.

12. Replay vocal (J29) : `PATCH /api/v1/voice/state` avec `allow_voice_replay` ; `VOICE_STATE_UPDATE`, les `voice_states` de `READY` et de `GUILD_CREATE` et les participants de `CALL_UPDATE` portent alors `allow_voice_replay: true` (absent sinon). L’opcode 4 ne le lit pas : couper son micro ne retire pas son accord. Le drapeau retombe à la sortie, à une nouvelle jonction et au déplacement. Chaque client purge aussitôt de son tampon local la voix d’un participant dont le drapeau tombe.

13. Clips vidéo (J61b) : `PATCH /api/v1/voice/state` avec `allow_stream_clips` ; les mêmes événements portent alors `allow_stream_clips: true` (absent sinon), avec les mêmes règles que le Replay vocal : l’opcode 4 ne le lit pas, et le drapeau retombe à la sortie, à une nouvelle jonction, au déplacement et au retour d’une place suspendue, et aussi à l’arrêt du partage. Un retrait répété est annoncé de nouveau. Chaque client arrête aussitôt son tampon et efface ses clips pas encore envoyés du partage dont le drapeau tombe.

Le maillage pair-à-pair convient aux petits salons : chaque participant ouvre une connexion vers chacun des autres.

## Tableau blanc (J30)

L’opcode 14 porte `{ "channel_id", "op", "seq"? }` ; `op` est un objet à `kind` :

- `stroke` : `id` (1 à 32 caractères `A-Za-z0-9_-`), `tool` (`pen`, `highlighter`, `eraser`), `color` (`#rrggbb`), `width` (1 à 48), `points` (1 à 256 points `[x, y]` entiers, 0 à 1600 et 0 à 900), `done` ; un même `id` du même auteur prolonge le trait jusqu’à `done: true` (4 096 points au plus) ;
- `shape` : `id`, `shape` (`line`, `arrow`, `rect`, `ellipse`), `color`, `width`, `from`, `to` ; un même `id` du même auteur remplace la forme (glisser en direct) ;
- `text` : `id`, `color`, `size` (8 à 96), `at`, `text` (1 à 200 caractères, sans caractère de contrôle) ;
- `remove` (`id`) : l’auteur, le créateur du tableau ou un modérateur ; `clear` : le créateur ou un modérateur ;
- `cursor` (`x`, `y`) : relayé, jamais gardé.

Le serveur valide chaque opération, l’applique au tableau en mémoire et la relaie en `WHITEBOARD_OP` aux autres participants. Débit par utilisateur : 240 opérations de dessin par 10 secondes et 120 curseurs par 10 secondes ; un curseur de trop est perdu sans réponse, une opération de dessin de trop est refusée par `WHITEBOARD_REJECTED` (`rate_limited`). L’interface groupe les points d’un trait toutes les 50 ms et n’envoie qu’un curseur par 100 ms.


## Activités (J52)

Référence complète : `activities.md`. Une session d’activité (`ActivitySession` : `session_id`, `activity_id` en `rcord:*` ou `app:<application_id>`, `channel_id`, `guild_id` facultatif, `host_id`, `state` en `lobby`, `playing` ou `finished`, `participants` avec rôle `player` ou `spectator`, `max_players`, `settings`, `shared_state`, `seq` monotone) vit en mémoire et se pilote par REST ; le gateway porte le temps réel.

- Opcode 15 `{ "session_id", "payload" }` : réservé aux joueurs, relayé tel quel en `ACTIVITY_ACTION` à tous les participants, émetteur compris. Opcode 16 `{ "session_id", "set", "unset" }` : réservé à l’hôte, appliqué à `shared_state` (256 clés, 64 Kio) puis relayé en `ACTIVITY_STATE_PATCH`.
- Seau par participant, commun aux deux opcodes : 20 messages par seconde, 16 Kio par message. Un refus ne ferme pas la connexion : l’émetteur reçoit `ACTIVITY_REJECTED` `{ session_id, reason, error? }` (`invalid`, `unknown_session`, `not_participant`, `spectator`, `not_host`, `rate_limited`, `payload_too_large`, `state_full`, `game`).
- Jeux natifs (J53a, `rcord:connect4` et `rcord:chess`) : l’opcode 15 porte une action du moteur (`{ "type": "drop", "column": 3 }`, `{ "type": "move", "uci": "e2e4" }`…), appliquée par le serveur ; chaque participant reçoit `ACTIVITY_GAME_STATE` `{ session_id, rev, game }` avec sa propre vue (les coups anticipés d’un joueur ne sont que dans la sienne). Un refus du moteur donne `ACTIVITY_REJECTED` `{ reason: "game", error }` (`malformed`, `not_a_player`, `not_host`, `wrong_phase`, `not_your_turn`, `illegal_move`, `column_full`, `invalid_options`, `need_two_players`, `nothing_pending`, `already_asked`, `disabled`, `too_many_premoves`, `no_claim`). L’opcode 16 est refusé (`game`). Après un `RESUME`, un `ACTIVITY_GAME_STATE` complet suit les `ACTIVITY_SESSION_UPDATE` ; après un `IDENTIFY`, l’état se relit dans `games` de `GET /activities/active`. Dans un salon vocal, la place d’un jeu suit la connexion au gateway, pas la présence vocale. Détail : section 6 de `activities.md`.
- `ACTIVITY_SESSION_CREATE`, `ACTIVITY_SESSION_UPDATE`, `ACTIVITY_SESSION_DELETE`, `ACTIVITY_STATE_PATCH` et `ACTIVITY_ACTION` ne vont qu’aux participants de la session. `ACTIVITY_CHANNEL_UPDATE` (`channel_id`, `guild_id`, `sessions` : résumés avec compteurs) va à ceux qui voient le salon, pour le badge « Activité en cours ».
- Après un `RESUME` réussi, le serveur renvoie un `ACTIVITY_SESSION_UPDATE` par session dont la personne est encore membre : c’est le snapshot courant. Après un `IDENTIFY`, le client relit `GET /api/v1/activities/active`.
- Une connexion perdue passe le participant à `connected: false` pendant 30 s ; l’hôte absent est remplacé aussitôt par le plus ancien joueur connecté.
- Aucun de ces événements n’est envoyé aux robots.

## Robots et intents (J31)

- `Identify` d’un robot : `{ "token": "Bot <jeton>", "intents"?: <masque>, "shard"?: [<numéro>, <nombre>] }` (`shard` : J67b, dernière section). Intents effectifs : ceux de l’application (`PUT /applications/{id}/intents`) ∩ ceux demandés (tous si absent), relus à chaque événement. `READY` porte `user.bot: true` et `application: { id, intents, sessions }` (intents effectifs ; depuis J51a-1, `sessions` compte les sessions gateway ouvertes par l’application au moment où celle-ci est admise, elle comprise : `1` pour une copie seule, `2` quand une autre copie du robot tourne déjà avec le même jeton ; le `READY` neuf d’une session en retard donne le compte du moment). Un robot qui ne doit tourner qu’une fois (Nex) refuse de démarrer quand son premier `READY` porte `sessions` supérieur à 1.
- Intents : `GUILDS` (`1 << 0` : `GUILD_CREATE`, `GUILD_UPDATE`, `GUILD_DELETE`, rôles, salons, permissions de salon, épingles, fils, forums, emojis), `GUILD_MEMBERS` (`1 << 1` : `GUILD_MEMBER_*`, `GUILD_BAN_*`), `GUILD_VOICE_STATES` (`1 << 7` : `VOICE_STATE_UPDATE`), `GUILD_MESSAGES` (`1 << 9` : `MESSAGE_*`, `TYPING_START`, `POLL_VOTE_UPDATE`), `GUILD_REACTIONS` (`1 << 10` : `REACTION_*`), `DIRECT_MESSAGES` (`1 << 12` : `DM_*`), `MESSAGE_CONTENT` (`1 << 15`). Défaut d’une nouvelle application : 513.
- Liste blanche : `READY`, `RESUMED`, `INTERACTION_CREATE` et, depuis J45, `VOICE_SERVER_UPDATE` et `VOICE_STATE_REFUSED` passent toujours ; tout autre événement n’est envoyé que si son intent est accordé, et un événement non classé ne l’est jamais (présence, réglages, amis, rappels, appels, voix, tableau blanc, `APPLICATION_COMMANDS_UPDATE` exclus). Sans `MESSAGE_CONTENT`, `content`, `attachments`, `embeds` et `app.embeds` de `MESSAGE_CREATE`/`MESSAGE_UPDATE` (et `DM_MESSAGE_*`) sont vidés, sauf message écrit par le robot ou qui le mentionne. Le filtrage précède la mise en file : un `Resume` ne rejoue que ce qui avait été admis.
- Un robot est abonné aux événements avant la lecture de son premier état : ce qui change pendant cette lecture est dans `READY`, le suit, ou les deux (un salon créé à cet instant peut être déjà listé quand son `CHANNEL_CREATE` arrive) ; rien ne manque.
- Protections : deux sessions au plus par robot (fermeture `4014`) ; 120 trames entrantes par minute et par session (fermeture `4008`) ; trois `Identify` par 30 secondes, puis attente doublée à chaque excès (1, 2, 4… jusqu’à 300 s), fermeture `4013` avec `retry_after=<s>` dans la raison, remise à zéro après une session tenue 60 secondes. Les opcodes 12, 13 et 14 sont ignorés pour un robot ; depuis J45, l’opcode 4 d’un robot rejoint, quitte ou règle un salon vocal (voir plus bas). La réinitialisation du jeton émet `SESSIONS_REVOKED` : les sessions du robot reçoivent `Invalid Session`.
- `INTERACTION_CREATE` (au robot seulement) : `id`, `token`, `application_id`, `guild_id`, `channel_id`, `user` (déclencheur), `data` (`{ type: "command", command_id, name, options: [{ name, type, value }] }` ou `{ type: "component", custom_id, component_type: "button" | "select", values }`), `message` (message cliqué, pour un composant).
- J45 : un robot envoie l’opcode 4 `{ guild_id, channel_id, self_mute?, self_deaf? }` pour rejoindre un salon vocal de serveur (salon `voice` seulement : ni scène, ni générateur de salons temporaires, ni appel privé), en changer ou le quitter (`channel_id: null`) ; le même salon met à jour la sourdine et le micro. Contrôles : membre, `VIEW_CHANNEL`, `CONNECT` et `SPEAK`, aucune exclusion temporaire ni règlement en attente, limite de places (sauf `MOVE_MEMBERS`), deux robots par salon et seize par instance (sous le verrou du registre), 20 jonctions par minute et 20 trames d’état par 10 secondes. `self_stream` et `self_video` sont toujours faux, le chuchotement est ignoré. Le robot reçoit `VOICE_SERVER_UPDATE` `{ guild_id, channel_id, endpoint, ticket, expires_in_secs, mode, frame_ms, packet_max_bytes, frames_per_second, encrypted? }` (un nouveau ticket à chaque jonction et à chaque opcode 4 vers son salon tant qu’il n’a pas de connexion audio ouverte), ou `VOICE_STATE_REFUSED` `{ guild_id, channel_id, code, message }` (40087, 40088, 40032 salon plein, 40035 exclusion, 40029 débit, 50005 droits illisibles pour le moment : rien n’est refusé, renvoyez l’opcode 4 plus tard). Ces deux événements passent toujours le filtre des intents ; `VOICE_STATE_UPDATE` d’un robot porte `bot: true`. Un robot est retiré du salon à la fermeture de son dernier gateway, à la perte de `VIEW_CHANNEL`, `CONNECT` ou `SPEAK` (aussitôt quand le serveur annonce le changement, au balayage de 30 secondes au plus sinon), à la suppression de son application et par un modérateur. `VOICE_SPEAKING` d’un robot est synthétisé par le serveur à partir des trames reçues (l’opcode 13 reste ignoré pour un robot).
- J45 : `INTERACTION_MODAL_CREATE` (connexions de la personne, jamais aux robots) porte la modale à afficher ; l’interface ne l’ouvre que dans l’onglet qui attend cette interaction. `INTERACTION_DEFERRED` (personne, jamais aux robots) `{ interaction_id, message_id }` suit un `deferred_update_message`.
- `APPLICATION_COMMANDS_UPDATE` (guilde, jamais aux robots) : `{ guild_id, application_id }`, après un `PUT` des commandes ou le départ d’un robot ; l’interface relit `GET /guilds/{id}/commands`.
- `GUILD_AUTOMATIONS_UPDATE` (J32, guilde, jamais aux robots) : `{ guild_id }`, après la création, la modification (interrupteur compris) ou la suppression d'une automatisation ; l'interface relit `GET /guilds/{id}/commands` et, si le panneau est ouvert, `GET /guilds/{id}/automations`. Une réponse d'automatisation arrive en `MESSAGE_CREATE` ordinaire (`author_bot`, `app.automation_id`, `app.author_name`), éphémère pour le seul déclencheur d'une commande.
- SDK officiels (J32) : `sdk/ts` (Node 22 ou plus, `fetch` et `WebSocket` natifs) et `sdk/python` (Python 3.11 ou plus, `asyncio`, client RFC 6455 en bibliothèque standard) envoient `Identify` avec `Bot <jeton>`, battent au rythme de `heartbeat_interval`, reprennent par `Resume` après `4009`, `4010`, `4008`, `Reconnect` ou une coupure (attente exponentielle de 0,5 à 60 s), attendent le `retry_after` d'un `4013`, et s'arrêtent sur `4014` ou un `Invalid Session` qui suit `Identify`.
- SDK officiels, version 0.2 (J46) : mêmes règles de connexion, plus la latence du battement (`latencyMs`, `latency`), un crochet de coupure qui marque les connexions vocales à rétablir, et la reprise de la voix d'un robot après `READY` ou `RESUMED` (le serveur retire un robot du salon vocal à la fermeture de son dernier gateway : le SDK renvoie l'opcode 4 vers le même salon, trois essais par minute) ; un `VOICE_SERVER_UPDATE` non sollicité (déplacement par un modérateur) est suivi, un `VOICE_STATE_UPDATE` du robot avec `channel_id: null` hors coupure du gateway clôt la connexion sans nouvel essai, et 40087, 40088, 40032, 40035 et 40004 sont définitifs. Côté REST, une fenêtre glissante tient d'avance les 20 requêtes par 10 secondes du robot en réservant 4 places aux réponses d'interaction ; un 429 `40029` (sans `Retry-After`) suspend toute la file jusqu'à la libération de la fenêtre.
- `MESSAGE_CREATE` et `MESSAGE_UPDATE` portent `author_bot` et `app` (embeds riches, composants, interaction, webhook, `ephemeral`) ; un message éphémère n’arrive qu’au déclencheur.

## Événements dispatch

Un événement de guilde n’est envoyé qu’aux connexions identifiées dont l’utilisateur est membre de cette guilde (appartenance mise en cache 30 secondes par connexion). Un événement de salon — `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `MESSAGE_DELETE_BULK`, `TYPING_START` (dans un salon), `REACTION_ADD`, `REACTION_REMOVE`, `CHANNEL_PINS_UPDATE`, `POLL_VOTE_UPDATE` (J13) — n’est en plus envoyé qu’aux membres qui ont `VIEW_CHANNEL` dans ce salon, calculé comme pour l’API REST. Le résultat est gardé par connexion et oublié à chaque `GUILD_UPDATE`, `GUILD_MEMBER_UPDATE`, `GUILD_ROLE_UPDATE`, `GUILD_ROLE_DELETE`, `CHANNEL_DELETE`, `CHANNEL_OVERWRITE_UPDATE`, `CHANNEL_OVERWRITE_DELETE` ou, depuis J19, `CHANNEL_PERMISSIONS_SYNC`, et au plus tard après 30 secondes : un changement de permission vaut pour les événements qui le suivent. `GUILD_CREATE`, `VOICE_SIGNAL`, `FRIEND_UPDATE`, `MESSAGE_ACK`, `GUILD_BAN_ADD`, `GUILD_BAN_REMOVE`, `AUDIT_LOG_ENTRY_CREATE` et tous les événements `DM_*` ne sont envoyés qu’aux connexions de leurs destinataires, calculés par le serveur au moment de l’envoi (pour les trois de modération : les membres qui détiennent alors la permission). Un membre qui quitte une guilde cesse d’en recevoir les événements dès son `GUILD_DELETE`, sans attendre l’expiration du cache.

| Événement | Destinataires | Charge utile |
| --- | --- | --- |
| `READY` | la connexion | `session_id`, `resume_gateway_url`, `user` (`id`, `username`, `is_instance_admin` et, depuis J7, `status` : présence choisie par l’utilisateur, `online` par défaut, `dnd` s’il a choisi « Ne pas déranger », `offline` s’il a choisi « Invisible » ; enregistrée en base depuis la migration `0014`, elle survit au redémarrage du serveur), `guilds`, `channels` (tous les salons de ces guildes), `presences` (membres visibles et connectés, par guilde ; depuis J26, aussi les amis visibles et connectés avec `guild_id: null`, et chaque entrée porte `custom_status` et `activities` selon les règles de `PRESENCE_UPDATE`), `voice_states`, `read_states` (un état de lecture par salon textuel ou, depuis J38, vocal visible et par message privé, voir `rest-api.md`), `settings` (depuis J7 : préférences d’interface et réglages de notifications, forme de `GET /users/@me/settings`), `calls` (depuis J10 : appels en cours dans les messages privés de l’utilisateur, forme de `CALL_UPDATE`), `emojis` (depuis J12 : tous les emojis personnalisés des guildes de l’utilisateur, forme de `GET /guilds/{id}/emojis`), `bookmarks` (depuis J13 : clés `{ id, message_id, attachment_id }` des signets de l’utilisateur, 1 000 au plus, du plus récent au plus ancien) ; depuis J10, `voice_states` comprend aussi les participants de ces appels |
| `RESUMED` | la connexion | objet vide ; les événements déjà numérotés sont rejoués, d’autres peuvent encore suivre |
| `GUILD_CREATE` | l’utilisateur qui crée ou rejoint la guilde | `guild` (`id`, `name`, `owner_id`, `icon_url`, `banner_url`), `channels`, `presences` (membres déjà présents, visibles et connectés, même forme que dans `READY`), `voice_states` (membres déjà dans un salon vocal que l’utilisateur voit, même forme que `VOICE_STATE_UPDATE`), `emojis` (J12 : emojis de la guilde) |
| `GUILD_UPDATE` | guilde | `id`, `name`, `owner_id`, `icon_url`, `banner_url` : nom, icône ou bannière modifiés (envoi de fichier depuis J12), propriété transférée ; depuis J56, la clé `tag` (`{ text, badge, color }` ou `null`) quand le tag du serveur change ou disparaît, et le client met à jour la pastille de chaque porteur |
| `GUILD_EMOJIS_UPDATE` (J12) | guilde | `guild_id`, `emojis` (liste complète des emojis de la guilde après un ajout ou une suppression) |
| `GUILD_STICKERS_UPDATE` (J37) | guilde | `guild_id`, `stickers` (liste complète des autocollants de la guilde après un ajout, une modification ou une suppression) |
| `MESSAGE_REACTION_REMOVE_ALL` (J37) | membres qui voient le salon | `guild_id`, `channel_id`, `message_id` : un modérateur a retiré toutes les réactions du message |
| `GIF_FAVORITES_UPDATE` (J37) | toutes les connexions de l’utilisateur | `favorites` (liste complète, comme `GET /users/@me/gif-favorites`) |
| `VOICE_CHANNEL_STATUS_UPDATE` (J38) | membres qui voient le salon vocal | `guild_id`, `channel_id`, `status` (vide quand il s’efface), `user_id` de l’auteur (absent pour un effacement automatique) |
| `GUILD_SCREENING_UPDATE` (J38) | membres de la guilde | `guild_id`, `enabled`, `description`, `rules`, `updated_at` ; jamais `pending` : un client ne lève l’attente locale que si `enabled` vaut faux |
| `MEMBER_SCREENING_UPDATE` (J38) | toutes les connexions du membre | `guild_id`, `user_id`, `pending` : règlement accepté (ou écran désactivé, ou propriété reçue alors que le membre était en attente), ou attente posée |
| `USER_GUILD_SETTINGS_UPDATE` (J38) | toutes les connexions de l’utilisateur | `guild_id`, `hide_muted_channels` |
| `MESSAGE_CROSSPOSTED` (J38) | membres qui voient le salon d’annonces | `guild_id`, `channel_id`, `message_id` : le message vient d’être publié vers les salons qui suivent celui-ci |
| `VOICE_INVITE_CREATE` (J39) | toutes les connexions de la personne invitée | `id`, `from` (utilisateur public), `guild_id`, `guild_name`, `channel_id`, `channel_name`, `created_at`, `expires_at` : invitation à rejoindre le salon vocal de l’expéditeur, jamais stockée |
| `USER_KEYBINDS_UPDATE` (J39) | toutes les connexions de l’utilisateur | `keybinds`, `updated_at` (comme `GET /users/@me/keybinds`) |
| `VOICE_STREAM_REQUEST` (J43) | toutes les connexions de la personne invitée à streamer | `id`, `from` (utilisateur public), `guild_id` (`null` pour un appel privé), `channel_id`, `created_at` : demande douce de partage d’écran, jamais stockée |
| `VOICE_RIGHTS_UPDATE` (J61a) | la seule personne concernée, toutes ses connexions ; jamais un robot | `guild_id`, `channel_id`, `dm_id` (appel privé), `status`, `lost` (absent si vide : `connect`, `speak`, `stream`, `priority`, `stage`). `suspended` : le serveur ne peut plus vérifier les droits, les chemins média sont fermés, la place est gardée ; le départ annoncé aux autres n’est pas envoyé à l’appareil concerné. `ready` : la place peut être reprise, refaire `POST /voice/join`. `reduced` : la personne reste, `lost` dit ce qu’elle a perdu. `ended` : la place est finie, `lost` contient `connect` si le droit d’y être est perdu |
| `VOICE_AGREEMENTS` (J61b) | toutes les connexions de la seule personne qui a demandé, jamais un robot | `guild_id` (`null` pour un appel privé), `channel_id`, `dm_id` (appel privé), `nonce` de la demande, `voice_replay` et `stream_clips` : personnes du salon dont l’accord est donné. Réponse à `POST /voice/agreements`, dans la même file que `VOICE_STATE_UPDATE` : un retrait déjà appliqué arrive toujours avant elle |
| `VOICE_CODEC_UPDATE` (J61a) | toutes les connexions de l’émetteur d’un partage ou d’une caméra en SFU | `channel_id`, `source` (`screen` ou `camera`), `codec` (`av1`, `vp9`, `h265`, `h264` ou `vp8`) : codec que tous les spectateurs décodent ; l’émetteur le met en tête de ses préférences et renégocie |
| `VOICE_MLS_EXTERNAL_SENDER`, `VOICE_MLS_CREATE`, `VOICE_MLS_PROPOSALS`, `VOICE_MLS_COMMIT`, `VOICE_MLS_WELCOME`, `VOICE_MLS_REJECTED`, `VOICE_MLS_RESET` (J62a) | toutes les connexions d’un participant humain du salon vocal ou de l’appel, seulement tant qu’il y est | `channel_id` et `to` (clé de session vocale visée), puis la charge décrite dans [voice-e2ee.md](voice-e2ee.md) |
| `GUILD_MEMBER_PROFILE_UPDATE` (J12) | guilde | profil de serveur complet du membre : `guild_id`, `user_id`, `nick`, `avatar_url`, `bio`, `accent_color` ; depuis J55-HS-b, `theme`, `avatar_decoration`, `profile_effect` et `nameplate` quand le membre les surcharge |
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
| `CHANNEL_DELETE` | membres qui voyaient le salon ou un salon de cette catégorie (toute la guilde avant le lot 5) | `id`, `guild_id` |
| `ATTACHMENT_LINKS_CLOSED` (lot 5) | toutes les sessions, jamais un robot | aucun champ : un compte a été supprimé ou une session fermée partout, les liens de pièces jointes déjà donnés ne répondent plus ; le client en redemande un au moment d’ouvrir un fichier. Les liens sont coupés tout de suite, à chaque fois ; l’annonce part aussitôt pour la première coupure, puis au plus une fois toutes les 5 secondes, la dernière coupure étant toujours annoncée |
| `CHANNEL_OVERWRITE_UPDATE` | membres qui voient le salon, et ceux qui le voyaient juste avant (toute la guilde avant le lot 5) | `guild_id`, `channel_id`, `target_id`, `target_kind`, `allow`, `deny` |
| `CHANNEL_OVERWRITE_DELETE` | membres qui voient le salon, et ceux qui le voyaient juste avant | `guild_id`, `channel_id`, `target_id` |
| `CHANNEL_PERMISSIONS_SYNC` (J19) | membres qui voient le salon, et ceux qui le voyaient juste avant | `guild_id`, `channel_id` : les permissions du salon ont changé en bloc (réglages propres supprimés par `POST /channels/{id}/sync-permissions`, ou salon changé de catégorie) ; le client relit `GET /guilds/{id}/overwrites` et ses propres permissions |
| `USER_UPDATE` | l’utilisateur, les membres de ses guildes, ses amis et, depuis J36, ses correspondants de messages privés | profil complet : `id`, `username`, `display_name`, `avatar_url`, `banner_url`, `bio` et, dans la seule trame reçue par le titulaire, `custom_status` (`null` chez les autres, qui lisent le statut personnalisé dans `PRESENCE_UPDATE`) ; chaque nouvel avatar ou bannière a une adresse neuve ; depuis J55-HS-b, `cosmetics` (`{}` quand tout est effacé) ; depuis J56, `cosmetics` porte aussi `profile_frame`, `display_name_style`, `custom_decoration` et `tag`, et l’événement part aussi au retrait automatique d’un tag ou d’une décoration d’instance |
| `USER_SETTINGS_UPDATE` | toutes les connexions de l’utilisateur, et elles seules | état complet des réglages après un `PATCH /users/@me/settings` : `ui` et `notifications` (forme de `GET /users/@me/settings`) ; le client remplace ses réglages par cette charge |
| `MESSAGE_CREATE` | membres qui voient le salon | le message complet : `id`, `channel_id`, `guild_id`, `author_id`, `content` (forme canonique), `reply_to`, `attachments` (avec leurs URL signées), `mentions` (utilisateurs), `mention_roles`, `mention_everyone`, `poll` (J13, seulement si le message porte un sondage), `embeds` (J18, seulement les aperçus de liens déjà en cache) |
| `MESSAGE_UPDATE` | membres qui voient le salon | `id`, `channel_id`, `guild_id`, `content`, `mentions`, `mention_roles`, `mention_everyone` et, depuis J18, `edited`, `embeds` (liste complète, vide comprise), `embeds_suppressed` (seulement à `true`) ; depuis J51e, `attachments` (liste complète) seulement quand l’édition a changé les fichiers du message, absent sinon |
| `MESSAGE_DELETE` | membres qui voient le salon | `id`, `channel_id`, `guild_id` et, depuis J20, `thread_id` pour un message de fil |
| `MESSAGE_DELETE_BULK` | membres qui voient le salon ; destinataires pour un message privé | `ids` (messages supprimés), `channel_id`, `guild_id` ; émis par la suppression en masse, par la purge d’un bannissement et, depuis J9, par la purge des durées de conservation, un par salon touché (au plus 500 identifiants par événement). Pour des messages privés expirés, la charge est `{ ids, dm_id }` sans `channel_id` ni `guild_id`, envoyée aux destinataires de la conversation |
| `TYPING_START` | membres qui voient le salon ; dans un message privé, les autres destinataires | `channel_id`, `guild_id` (`null` pour un message privé), `user_id` |
| `MESSAGE_ACK` | toutes les connexions de l’utilisateur qui vient de marquer un salon ou un message privé comme lu | un état de lecture : `channel_id`, `guild_id`, `last_read_message_id`, `last_message_id`, `mention_count`, `unread_count` |
| `PRESENCE_UPDATE` | guilde, amis, depuis J26 l’utilisateur lui-même | `user_id`, `guild_id` (`null` pour un ami ou pour soi), `status` ; depuis J26 `custom_status` (`text`, `emoji`, `expires_at`) et `activities`, absents quand ils sont vides |
| `VOICE_STATE_UPDATE` | membres qui voient le salon, voir « Qui sait qui est en vocal » ; destinataires du message privé pour un appel privé | `guild_id` (`null` pour un appel privé), `dm_id` (appel privé seulement), `channel_id` (`null` = a quitté ; l’identifiant du message privé pour un appel privé), `user_id`, `self_mute`, `self_deaf`, `self_stream`, `self_video`, `server_mute`, `server_deaf`, `occupied_since` (J16 : heure Unix en millisecondes depuis laquelle le salon, ou l’appel, est occupé sans interruption ; absente d’un départ ; la même pour tous ses participants, reprise dans `READY.voice_states` et `GUILD_CREATE.voice_states`, remise à l’heure courante quand le salon se vide puis se remplit) ; `self_stream` et `self_video` repassent à `false` quand le membre change de salon ou perd `STREAM` ; `encrypted: true` (J62b, absent sinon) quand l’appel en cours est chiffré, le même pour tous ses participants |
| `VOICE_MODE_UPDATE` | membres qui voient le salon ; destinataires pour un appel privé | `guild_id`, `channel_id`, `dm_id` (appel privé), `mode` (`sfu` ou `p2p`) |
| `VOICE_SPEAKING` | membres qui voient le salon ; destinataires pour un appel privé ; seulement les cibles quand l’émetteur chuchote (J24) | `guild_id`, `channel_id`, `dm_id` (appel privé), `user_id`, `speaking` ; au début et à chaque changement d’un chuchotement, un `speaking: false` de l’émetteur part vers tout le salon |
| `VOICE_WHISPER_UPDATE` (J24) | l’émetteur et ses cibles seulement, jamais les autres participants | `guild_id`, `channel_id`, `dm_id` (appel privé), `user_id` (l’émetteur), `targets` : la liste complète pour l’émetteur, `[destinataire]` pour une cible, `[]` pour une cible retirée et pour tous quand le chuchotement s’arrête (y compris au départ, au déplacement ou à une nouvelle jonction de l’émetteur) ; une cible qui rejoint le salon où on lui chuchote le reçoit de nouveau |
| `VOICE_SOUNDBOARD` (J11) | guilde ; destinataires pour un appel privé | `guild_id`, `channel_id`, `dm_id` (appel privé), `user_id`, `sound_id` (son de serveur) ou `builtin` (son intégré), `name`, `emoji`, `duration_ms` : un participant joue un son, l’interface affiche un badge animé sur son avatar pendant la durée du son ; depuis J56, `entrance: true` et `volume` (0 à 1) pour un son d’entrée, envoyé aux seuls membres présents dans le salon rejoint et joué localement par chaque auditeur (réglage « Jouer les sons d’entrée vocal », volume du soundboard, jamais en sourdine ni pour un membre mis en sourdine soundboard) |
| `CALL_RINGING` | chaque destinataire du message privé | état complet de l’appel qui vient de s’ouvrir ou de resonner : `dm_id`, `caller_id`, `ringing` (destinataires qui sonnent), `participants` (`user_id`, `self_mute`, `self_deaf`, `self_stream`, `self_video`) ; le client ne fait sonner que si son identifiant figure dans `ringing` |
| `CALL_UPDATE` | chaque destinataire | même forme que `CALL_RINGING`, après une arrivée, un départ, un changement de drapeaux, un refus ou la fin de la sonnerie |
| `CALL_ENDED` | chaque destinataire | `dm_id`, `reason` (`left`, `unanswered`, `declined`, `blocked`) |
| `REACTION_ADD`, `REACTION_REMOVE` | membres qui voient le salon | `guild_id`, `channel_id`, `message_id`, `user_id`, `emoji`, `burst` (J58b : `true` pour une Super Réaction) |
| `CHANNEL_PINS_UPDATE` | membres qui voient le salon | `guild_id`, `channel_id`, `message_id`, `pinned` |
| `FRIEND_UPDATE` | chaque utilisateur concerné | `user` (l’autre utilisateur), `kind` (`null` = relation supprimée), `status` pour un ami |
| `FRIEND_NICKNAME_UPDATE` (J36) | les seules sessions de l’utilisateur qui a donné le surnom | `user_id` (l’ami), `nickname` (`null` = effacé) ; `GET /friends` renvoie le surnom dans `nickname` |
| `USER_CONNECTIONS_UPDATE` (J46b) | toutes les connexions de l’utilisateur | `connections` : liste complète de ses connexions vérifiées, même forme que `GET /users/@me/connections` (sans aucun jeton), après un ajout (fin d’un flux OAuth ou OpenID dans un autre navigateur compris), une actualisation, un changement d’interrupteur ou une déconnexion ; jamais envoyé à un robot (`event_gate` : `Never`) |
| `DM_MESSAGE_CREATE` | chaque destinataire du salon privé | `channel` (`id`, `is_group`, `name`, `recipients`), `message` (le message privé complet : `id`, `dm_id`, `author_id`, `content`, `edited`, `reply_to`, `pinned`, `reactions`, `attachments`, `mentions`, `mention_roles`, `mention_everyone`, `poll` depuis J13) |
| `DM_MESSAGE_UPDATE` | chaque destinataire | `id`, `dm_id`, `content`, `mentions`, `mention_everyone` et, depuis J18, `edited`, `embeds`, `embeds_suppressed` |
| `DM_MESSAGE_DELETE` | chaque destinataire | `id`, `dm_id` |
| `DM_REACTION_ADD`, `DM_REACTION_REMOVE` | chaque destinataire | `dm_id`, `message_id`, `user_id`, `emoji`, `burst` (J58b) |
| `DM_PINS_UPDATE` | chaque destinataire | `dm_id`, `message_id`, `pinned` |
| `POLL_VOTE_UPDATE` (J13) | salon (avec `VIEW_CHANNEL`) ou chaque destinataire du message privé | `message_id`, `guild_id`, `channel_id` (salon) ou `dm_id` (message privé, les deux autres à `null`), `user_id` (le votant), `answer_ids` (son nouveau choix, vide s’il retire son vote), `tallies` (`[{ answer_id, votes }]` pour toutes les réponses), `voters` ; le client met à jour les compteurs et, si `user_id` est le sien, `me_voted` |
| `BOOKMARK_CREATE` (J13) | les connexions de l’utilisateur | le signet complet, forme de `POST /users/@me/bookmarks` |
| `BOOKMARK_DELETE` (J13) | les connexions de l’utilisateur | `id`, `message_id`, `attachment_id` |
| `THREAD_CREATE`, `THREAD_UPDATE` (J20) | membres qui voient le salon du fil | le fil complet : `id`, `guild_id`, `parent_channel_id`, `starter_message_id`, `creator_id`, `name`, `archived`, `message_count`, `last_message_id`, `created_at` ; `THREAD_UPDATE` suit un renommage, un archivage et chaque message envoyé ou supprimé dans le fil |
| `GUILD_EVENT_CREATE`, `GUILD_EVENT_UPDATE` (J20) | guilde | l’événement complet (forme de `GET /guilds/{id}/events`), `interested` toujours à `false` : le client garde sa propre marque ; `channel_id` vaut `null` pour qui ne voit pas ce salon ; un compte protégé reçoit `GUILD_EVENT_DELETE` à la place quand l’événement se tient dans un salon 18+, ou s’y tenait avant que ce salon soit supprimé ou retiré |
| `GUILD_EVENT_DELETE` (J20) | guilde | `guild_id`, `id` |
| `GUILD_EVENT_USER_ADD`, `GUILD_EVENT_USER_REMOVE` (J20) | guilde | `guild_id`, `event_id`, `user_id`, `interested_count` |
| `GUILD_EVENT_REMINDER` (J28) | les connexions du membre intéressé | `guild_id`, `event` (l’événement vu par ce membre, `interested: true`), `starts_in_secs` ; envoyé une fois par heure de début, 15 minutes avant, s’il est encore membre |
| `DM_UPDATE` (J20) | chaque destinataire du groupe, nouveau membre compris ; depuis J62b, aussi les deux personnes d’une conversation dont le chiffrement des appels change | la conversation complète : `id`, `is_group`, `name`, `recipients`, `owner_id`, `icon_url`, et `call_encrypted: true` quand ses appels sont chiffrés (absent sinon) |
| `DM_DELETE` (J20) | le membre retiré du groupe ou qui vient de le quitter ; depuis J40, toutes les connexions de l’utilisateur qui ferme une conversation à deux (`POST /dms/{id}/close`) | `id` |
| `CLOSE_FRIENDS_UPDATE` (J22) | les connexions de l’utilisateur dont la liste a changé, et lui seul | `close_friends` : la liste complète des identifiants de ses amis proches (après un ajout, un retrait, un ami retiré ou bloqué, ou la suppression du compte d’un ami proche) |
| `REMINDER_CREATE` (J23) | les connexions du propriétaire du rappel | le rappel complet, avec `preview` (forme de `POST /users/@me/reminders`) |
| `REMINDER_DELETE` (J23) | les connexions du propriétaire du rappel | `id`, `message_id` |
| `REMINDER_TRIGGERED` (J23) | les connexions du propriétaire du rappel | le rappel échu, `fired: true`, sans `preview` (l’accès au message a pu changer depuis la création) |
| `FORUM_UPDATE` (J27) | les membres qui voient le forum | `{ channel_id, auto_archive_secs, tags }` après un changement de tag ou de délai d’archivage |
| `FORUM_POST_UPDATE` (J27) | les membres qui voient le forum | `{ channel_id, post }` : le post complet (`thread`, `tag_ids`, `pinned`, `locked`, `last_activity_at`, `preview`, `attachment_count`) à sa création, à chaque réponse, modification ou archivage |
| `WATCH_STATE_UPDATE` (J30) | les participants présents du salon vocal ou de l’appel | `{ channel_id, guild_id?, dm_id?, state, server_time_ms }` comme `GET /voice/watch` ; `state: null` à l’arrêt de la session |
| `WHITEBOARD_OP` (J30) | les autres participants du tableau | `{ channel_id, user_id, op }` : une opération acceptée (`op` comme l’opcode 14) |
| `WHITEBOARD_PRESENCE` (J30) | les participants du tableau | `{ channel_id, viewers }` après une jonction, un départ, une déconnexion ou la fermeture d’un tableau inactif (`viewers` vide) |
| `WHITEBOARD_REJECTED` (J30) | l’auteur de l’opération refusée, une fois par 2 secondes au plus | `{ channel_id, seq?, reason }` : `rate_limited`, `read_only`, `not_joined`, `forbidden`, `foreign_item`, `board_full`, `invalid_*`, `out_of_bounds` ; le client relit alors l’instantané |
| `E2EE_KEY_UPDATE` (J30) | les connexions de l’utilisateur et de ses correspondants de conversations secrètes | `{ user_id, key_id, dm_ids }` après la publication d’une nouvelle clé publique ; chaque correspondant ne reçoit dans `dm_ids` que les conversations secrètes qu’il partage avec l’utilisateur (depuis l’audit J59b), l’utilisateur les reçoit toutes |
| `E2EE_DEVICES_UPDATE` (J59b) | les connexions de l’utilisateur et de ses correspondants de conversations secrètes | `{ user_id, version, dm_ids }` après la publication d’une nouvelle liste signée d’appareils ; `dm_ids` limité comme pour `E2EE_KEY_UPDATE` ; jamais envoyé aux robots |
| `E2EE_PREKEYS_LOW` (J59b) | les connexions du propriétaire de l’appareil | `{ device_id, remaining }` quand le stock de pré-clés à usage unique de l’appareil passe sous 10 ; jamais envoyé aux robots |
| `VOICE_SIGNAL` | le pair visé | `guild_id` (`null` pour un appel privé), `channel_id`, `dm_id` (appel privé), `user_id` (émetteur), `kind`, puis `sdp` ou `candidate`, `sdp_mid`, `sdp_mline_index` |
| `VOICE_SERVER_UPDATE` (J45) | le seul robot | `guild_id`, `channel_id`, `endpoint` (`/api/v1/voice/bot`), `ticket` (64 caractères hexadécimaux, usage unique, 60 secondes), `expires_in_secs`, `mode`, `frame_ms` (20), `packet_max_bytes` (1 276), `frames_per_second` (50) : réponse à un opcode 4 accepté, ou nouveau salon après un déplacement par un modérateur |
| `VOICE_STATE_REFUSED` (J45) | le seul robot | `guild_id`, `channel_id`, `code` (40087, 40088, 40032, 40035, 40029, 50005…), `message` : opcode 4 refusé |
| `INTERACTION_MODAL_CREATE` (J45) | les connexions de la personne qui a déclenché l’interaction (jamais aux robots) | `ModalCreate` : `id`, `interaction_id`, `application_id`, `application_name`, `application_icon_url`, `guild_id`, `channel_id`, `custom_id`, `title`, `components`, `expires_at_ms` |
| `INTERACTION_DEFERRED` (J45) | les connexions de la personne (jamais aux robots) | `interaction_id`, `message_id` : le robot a accusé un clic par `deferred_update_message` |
| `STAGE_STATE_UPDATE` (J35) | membres qui voient le salon (intent `GUILD_VOICE_STATES` pour un robot) | état complet d’une conférence `{ guild_id, channel_id, topic, speakers, listeners, requests: [{ user_id, requested_at }] }` après une arrivée, un départ, une main levée ou baissée, une promotion, un renvoi ou un changement de sujet |
| `SYSTEM_CARD_UPDATE` (J34) | les connexions du titulaire de l’alerte | `{ dm_id, message_id, card }` après « C’était moi » ou une révocation depuis une alerte de connexion |

Précisions :

- Depuis J40, `USER_SETTINGS_UPDATE` part aussi sans requête, quand le serveur lève une sourdine temporaire arrivée à échéance (balayage toutes les 5 s) : la charge est l’état complet des réglages, où le `muted_until` échu vaut `null`. Les réglages de notification acceptent la portée `dm` (`scope_id` : la conversation privée). `MESSAGE_ACK` part une fois par conversation réellement marquée par `POST /users/@me/inbox/ack`. Une conversation fermée revient dans `DM_MESSAGE_CREATE` au message suivant (avec `channel`), comme une conversation inconnue.
- Depuis J35, `VOICE_STATE_UPDATE` d’une conférence porte `stage_role` (`speaker` ou `listener`) et, pour une main levée, `request_to_speak_at` (millisecondes Unix) ; les deux champs sont absents hors conférence. Un salon `kind: "stage"` arrive dans `CHANNEL_CREATE`, `GUILD_CREATE` et `READY`. `MESSAGE_CREATE` d’un article de flux porte `app.feed_id`. `USER_SETTINGS_UPDATE` porte `ui.data_saver_mode`. Depuis J47e, il porte aussi `ui.avatar_motion` (`hover` ou `always`) dès que le compte l’a choisi. Depuis J58-fix-a, `READY.settings.ui` et `USER_SETTINGS_UPDATE` portent `ui.streamer_mode` (absent ou `null` tant que le compte ne l’a jamais réglé, sinon `{ enabled, hide_invites, hide_personal, mute_notifications, mute_sounds }`) : chaque session l’applique aussitôt, sans recharger, et garde ses propres détections automatiques (partage d’écran, OBS). Le serveur l’applique aux notifications poussées (`docs/protocol/rest-api.md`, « Web Push »).
- Depuis J34, un message privé du fil officiel peut porter `message.system_card` (alerte de connexion, rapport de santé, notes de version, voir `rest-api.md`) ; l’`Identify` d’un compte humain déclenche en tâche détachée la vérification des notes de version, qui peut produire un `DM_MESSAGE_CREATE` juste après `READY`. `AFK_NOTICE`, `AFK_RETURN` (J44) et `SYSTEM_CARD_UPDATE` ne sont jamais envoyés aux robots.
- Depuis J33, le fil officiel du compte `rcord` arrive dans `DM_MESSAGE_CREATE` avec `channel.is_system_dm: true`, un destinataire `system: true` et `message.system_notice_kind` (`security`, `announcement`, `moderation`, `export`). Les annonces générales sont diffusées par lots de 100 événements espacés de 200 ms ; une connexion qui prend du retard sur le bus reste fermée comme avant. Un heartbeat (opcode 1) envoyé hors cadence reçoit toujours son `HEARTBEAT_ACK` : `/diagnostics`, commande intégrée du client, s’en sert pour mesurer la latence du gateway.
- Depuis J51d-2, les événements `AFK_NOTICE` et `AFK_RETURN` n’existent plus : l’absence est une fonction de Nex (`/afk`), qui prévient par ses propres messages.
- Depuis J30, `DM_MESSAGE_CREATE` d’une conversation secrète porte `channel.is_encrypted: true` et, dans `message`, `content: ""` et `encrypted` (`ciphertext`, `nonce`, `sender_key_id`) ; le client déchiffre localement et n’affiche dans une notification que « Message chiffré ». Watch Together n’est pas dans `READY` : un client qui rejoint un salon vocal ou se reconnecte relit `GET /voice/watch` ; un tableau blanc se relit par son `GET` après `WHITEBOARD_REJECTED` et se rejoint de nouveau après `READY` ou `RESUMED`.
- Depuis J37, `MESSAGE_CREATE` et `DM_MESSAGE_CREATE` portent `stickers` (autocollants envoyés) et `forwarded` (instantané d’un message transféré) quand ils existent ; `MESSAGE_ACK` porte `manual: true` quand l’utilisateur a lui-même reculé son marqueur (« Marquer comme non lu ») : un client applique alors cet état même s’il est plus ancien que le sien, au lieu d’ignorer l’acquittement en arrière. Pour les robots, `GUILD_STICKERS_UPDATE` relève de l’intent `GUILDS`, `MESSAGE_REACTION_REMOVE_ALL` de `GUILD_REACTIONS`, `GIF_FAVORITES_UPDATE` n’est jamais envoyé.
- Depuis J28, `READY` porte `saved_channel_id` (salon « Messages enregistrés » de l’utilisateur, absent tant qu’il n’existe pas) ; ce salon arrive dans `DM_UPDATE` et `DM_MESSAGE_CREATE` avec `channel.saved_notes: true` vers toutes les sessions de son propriétaire, seul destinataire. Les pièces jointes marquées portent `spoiler: true`. Les réponses d’un fil gardent leurs `REACTION_ADD` et `REACTION_REMOVE` (avec le `channel_id` du salon parent) : un client les applique aussi à son panneau de fil.
- Depuis J27, `READY.settings.ui` et `USER_SETTINGS_UPDATE` portent `guild_folders` (absent quand la liste est vide), déjà débarrassé des serveurs quittés. `MESSAGE_CREATE` d’une alerte AutoMod porte `automod` (`rule_id`, `rule_name`, `trigger_type`, `channel_id`, `matched`, `blocked`, `timeout_secs`) ; son `author_id` est l’auteur du message filtré. Un salon forum arrive dans `GUILD_CREATE` et `CHANNEL_CREATE` avec `kind: "forum"` ; son premier message de post arrive en `MESSAGE_CREATE` du forum avant `THREAD_CREATE`. Une exclusion temporaire (manuelle ou par AutoMod) part en `GUILD_MEMBER_UPDATE` avec `communication_disabled_until` ; sa levée, sans ce champ.
- Depuis J26, `READY.user` porte aussi `custom_status` et `activities` de l’utilisateur (sa vue complète, même Invisible). Quand un ami accepte une demande, il reçoit après `FRIEND_UPDATE` un `PRESENCE_UPDATE` de son nouvel ami si celui-ci a un statut personnalisé ou une activité ; un nouveau membre d’une guilde est suivi de même d’un `PRESENCE_UPDATE` vers la guilde.
- Depuis J23, `MESSAGE_CREATE` porte `silent: true` pour un message silencieux et `expires_at` (secondes Unix) pour un message éphémère ; `DM_MESSAGE_CREATE` les porte dans `message`. Un client ne joue aucun son ni notification pour un message silencieux, mais compte ses non-lus et ses mentions. `MESSAGE_DELETE_BULK` annonce aussi l’expiration des messages éphémères (boucle de 15 s), dans les salons comme dans les conversations privées. `READY` porte `reminders` ; un client qui reçoit `MESSAGE_DELETE`, `DM_MESSAGE_DELETE` ou `MESSAGE_DELETE_BULK` oublie les rappels de ces messages (le serveur les a supprimés sans autre événement).
- Depuis J22, `READY` porte `close_friends` (identifiants des amis proches de l’utilisateur, du plus ancien ajout au plus récent) et `settings.ui.dnd_allow_close_friends` ; `CLOSE_FRIENDS_UPDATE` remplace la liste entière : l’appliquer deux fois est sans effet. L’interface ne joue aucun effet sonore pendant 1,5 s après `READY`, pour qu’une reconnexion ou un rechargement ne rejoue pas les arrivées des participants déjà présents.
- Depuis J20, `MESSAGE_CREATE` porte `thread_id` pour un message de fil : un client ne l’ajoute pas à l’historique du salon et ne compte ni non-lu ni mention. `DM_MESSAGE_CREATE` porte `owner_id` et `icon_url` dans `channel`. `READY` porte `dm_privacy` et `friend_request_privacy` dans `settings.ui`.
- Les marques d’intérêt et le statut d’un événement de serveur qui change avec l’heure (début, fin) ne donnent lieu à aucun envoi : le client recalcule le statut à partir de `starts_at` et `ends_at`.
- Un réordonnancement (`PATCH /guilds/{id}/channels`) émet un `CHANNEL_UPDATE` par salon réellement déplacé, dans l’ordre de la requête.
- Depuis J19, le sujet d’un salon ne part jamais vers un membre qui ne voit pas ce salon : le `CHANNEL_UPDATE` de guilde porte un `topic` vide, et un second `CHANNEL_UPDATE`, limité aux membres qui ont `VIEW_CHANNEL`, porte le salon complet. Un client applique les deux dans l’ordre. Un membre qui gagne ensuite l’accès relit la liste des salons (l’interface le fait à chaque `CHANNEL_OVERWRITE_*` et `CHANNEL_PERMISSIONS_SYNC`).
- `POST /guilds/{id}/ack` (J19) émet un `MESSAGE_ACK` par salon dont l’état de lecture a changé, vers toutes les connexions de l’appelant ; il n’existe pas d’événement d’acquittement de guilde.
- Depuis J58-fix-c, la suppression d’un compte envoie `DM_MESSAGE_UPDATE` (avec `edited: false`) aux membres de chaque groupe dont l’avis de départ est renommé « Utilisateur supprimé », pour que les clients ouverts le mettent à jour sans rechargement.
- Depuis J18, `MESSAGE_UPDATE` et `DM_MESSAGE_UPDATE` servent aussi quand seuls les aperçus de liens changent (aperçu résolu en tâche de fond, aperçus masqués ou rétablis) : `content` et les mentions sont alors ceux du message tel qu’il est, et `edited` dit si le message a réellement été modifié. Un client ne doit donc plus marquer « modifié » tout message qui reçoit cet événement : il recopie `edited` (absent, venant d’un serveur plus ancien, il vaut `true`) et remplace sa liste `embeds` quand le champ est présent.
- La suppression d’une catégorie n’émet que son `CHANNEL_DELETE` : ses salons repassent à `parent_id: null` et le client doit l’appliquer lui-même.
- Le rôle « tout le monde » est un rôle comme les autres dans ces événements ; son `id` est égal à son `guild_id`. Un changement de ses permissions arrive en `GUILD_ROLE_UPDATE`.
- Les URL signées contenues dans `MESSAGE_CREATE` et `DM_MESSAGE_CREATE` sont celles que renverrait l’API REST au même instant : elles expirent de la même façon, et un événement rejoué par `Resume` peut donc porter un lien périmé, à rafraîchir par la route `…/attachments` du message.
- Depuis J38, `READY` porte `hidden_muted_guilds` (serveurs où l’utilisateur masque les salons en sourdine) et `screening_pending` (serveurs dont il doit encore accepter le règlement), omis quand ils sont vides ; `GUILD_CREATE` porte `screening_pending: true` quand l’arrivant doit accepter le règlement ; `read_states` de `READY` comprend aussi les salons vocaux, dont le chat texte garde un état de lecture. Les salons créés et supprimés automatiquement par « Rejoindre pour créer » passent par `CHANNEL_CREATE` (avec `temp_voice_owner_id`) et `CHANNEL_DELETE` ordinaires. Pour les robots, `VOICE_CHANNEL_STATUS_UPDATE` relève de `GUILD_VOICE_STATES`, `GUILD_SCREENING_UPDATE` de `GUILDS`, `MESSAGE_CROSSPOSTED` de `GUILD_MESSAGES` ; `MEMBER_SCREENING_UPDATE` et `USER_GUILD_SETTINGS_UPDATE` ne leur sont jamais envoyés.
- Depuis J39, `VOICE_INVITE_CREATE` et `USER_KEYBINDS_UPDATE` ne sont jamais envoyés aux robots (`VOICE_STREAM_REQUEST` non plus, depuis J43, ni `VOICE_CODEC_UPDATE` et `VOICE_RIGHTS_UPDATE` depuis J61a, ni `VOICE_AGREEMENTS` depuis J61b, ni les sept événements `VOICE_MLS_*` depuis J62a, dont les opcodes 17 à 20 sont ignorés pour une session de robot) ; les aperçus de direct ne passent par aucun événement (le client relit l’image au survol, toutes les 15 secondes).
- `MESSAGE_CREATE` ne dit pas à chaque destinataire s’il est personnellement mentionné : le client le déduit de `mentions`, de `mention_roles` croisé avec ses rôles, et de `mention_everyone`. Les compteurs exacts sont ceux de `GET /read-states`.
- L’auteur d’un message ne reçoit pas de `MESSAGE_ACK` pour l’avancée de son propre état de lecture : le client l’applique de lui-même sur le `MESSAGE_CREATE` ou le `DM_MESSAGE_CREATE` dont il est l’auteur.
- Un événement peut arriver en double à un même client (`USER_UPDATE` part vers chaque guilde commune et vers les amis ; l’auteur d’un changement reçoit aussi la réponse REST). Chaque charge utile décrit un état complet : l’appliquer deux fois est sans effet.

Ce que les clients du dépôt appliquent : l’interface web (`store.ts`) traite tous les événements ci-dessus. `rcord-client-core` ne tient que les guildes, les salons, les messages, le profil de l’utilisateur connecté et, depuis J7, ses réglages et son statut : il applique `READY` (dont `settings` et `user.status`), `GUILD_CREATE`, `GUILD_UPDATE`, `GUILD_DELETE`, `CHANNEL_CREATE`, `CHANNEL_UPDATE`, `CHANNEL_DELETE`, `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `MESSAGE_DELETE`, `USER_UPDATE` (pour soi) et `USER_SETTINGS_UPDATE`, et ignore les événements de membres, de rôles, de réglages de salon, d’écriture, de lecture et de messages privés faute de liste correspondante.

## Durcissement J47d

- Reprise après retard : une session qui perd des événements reçoit `Reconnect`, puis la fermeture `4010` ; son `Resume` est accepté et répond d’abord par un `READY` complet (même `session_id`, instantané frais), puis `RESUMED`. Avant J47d, ce `Resume` était refusé par `Invalid Session`.
- `PRESENCE_UPDATE` est regroupé : un destinataire reçoit une seule trame par changement, quel que soit le nombre de guildes partagées (`guild_id` = première guilde commune, `null` pour un ami seul) ; au-delà de 24 changements en 10 s pour un même compte, seul le dernier état part en fin de fenêtre.
- Qui sait qui est en vocal : `VOICE_STATE_UPDATE` et les `voice_states` de `READY` et de `GUILD_CREATE` ne parlent que des salons où le destinataire a `VIEW_CHANNEL`, robots et modérateurs compris. Le serveur le vérifie pour chaque session, à chaque trame. Une personne qui passe d’un salon visible à un salon caché arrive comme un départ ordinaire (`channel_id: null`), sans que le nouveau salon soit nommé ; l’inverse arrive comme une entrée. Quand un rôle, une permission de salon ou une catégorie change, le serveur envoie aussitôt les départs des salons devenus cachés et les entrées des salons devenus visibles. Chacun reçoit toujours ses propres états. Pour suivre un salon privé, un robot doit donc le voir.
- `VOICE_STATE_UPDATE` porte `suppress: true` quand le membre n’a pas `SPEAK` dans un salon vocal ou un appel de guilde (pas en scène, où le rôle de scène fait la règle) ; le champ est absent sinon. Le serveur coupe sa voix au relais et au SFU comme une sourdine serveur.
- `STAGE_STATE_UPDATE` ne part qu’aux membres qui voient le salon de la scène.

## Accueil et anti-raid (J48)

| Événement | Destinataires | Charge utile |
| --- | --- | --- |
| `GUILD_ONBOARDING_UPDATE` | guilde | `guild_id`, `enabled`, `updated_at` : l’accueil a changé ; le client relit `GET /guilds/{id}/onboarding` s’il l’affiche (aucune question ni aucun salon dans la trame, qui part à tous les membres) |
| `GUILD_RAID_UPDATE` | membres qui ont `MANAGE_GUILD` | état du confinement (`guild_id`, `active`, `rule_id`, `started_at`, `until`, `joins`, `pause_invites`, `hold_newcomers`) à son ouverture et à sa levée ; une fin par échéance n’émet rien (le client compare `until` à l’heure) |

Robots : `GUILD_ONBOARDING_UPDATE` relève de l’intent `GUILDS` ; `GUILD_RAID_UPDATE` n’est jamais envoyé à un robot (`event_gate`), les routes du confinement leur étant fermées.

## API des robots v3 (J50a)

| Événement | Destinataires | Charge utile |
| --- | --- | --- |
| `INTERACTION_CREATE` (menu `USER`) | robot visé | `data: { type: "user_command", command_id, name, target_id, resolved: { users: { "<id>": User }, members: { "<id>": { role_ids, nick?, timed_out_until?, permissions } } } }` (`permissions` : celles de la cible dans le salon de l’interaction) |
| `INTERACTION_CREATE` (menu `MESSAGE`) | robot visé | `data: { type: "message_command", command_id, name, target_id, resolved: { messages: { "<id>": Message }, users: { "<auteur>": User } } }` ; le message est complet (contenu, pièces jointes, embeds) même sans l’intent `MESSAGE_CONTENT` |
| `CHANNEL_CREATE`, `CHANNEL_UPDATE` | membres qui voient le salon | salon complet avec `permission_overwrites: [{ id, type, allow, deny }]` ; un membre qui ne le voit plus n’en reçoit rien et ne le retrouve plus dans `GET /guilds/{id}/channels` ni dans `READY` |
| `CHANNEL_OVERWRITE_UPDATE`, `CHANNEL_OVERWRITE_DELETE` | membres qui voient le salon, et ceux qui le voyaient juste avant | inchangés ; ils précèdent `CHANNEL_UPDATE` et vident le cache de visibilité des connexions, le client relit alors sa liste de salons |
| `VOICE_STATE_UPDATE` | membres qui voient le salon | un robot peut apparaître dans un salon de chaque serveur ; son départ d’un serveur (`channel_id: null`, `guild_id`) ne touche pas ses autres sièges |
| `VOICE_STATE_REFUSED` | robot | `40088` quand le plafond global `RCORD_BOT_VOICE_MAX` est atteint |

Choix rcord : `data.type` reste le discriminant textuel du protocole rcord (`"command"`, `"component"`, …) ; le type numérique de la commande (2 ou 3) est porté par l’objet commande. L’interface relit sa liste de salons à chaque `CHANNEL_OVERWRITE_*`, `CHANNEL_PERMISSIONS_SYNC`, changement de rôle du serveur ou de ses propres rôles.

## Bot officiel de l’instance (J51d-1)

| Événement | Destinataires | Charge utile |
| --- | --- | --- |
| `READY` | toute connexion | `user.official: true` pour le seul compte robot désigné comme bot officiel ; absent ailleurs. Même champ dans les `User` des membres et des MP |
| `INTERACTION_CREATE` (MP) | bot officiel | `context: "bot_dm"`, `dm_id`, `channel_id` (l’identifiant du MP), sans `guild_id` ; `data` comme dans un serveur (`command`, `component`, `modal_submit`) |
| `DM_MESSAGE_CREATE` | membres du MP | `message.app` (`embeds`, `components`, `interaction`, `ephemeral`, `application_id`) pour un message de Nex ; une réponse éphémère ne part qu’à la personne qui a lancé l’interaction et n’est pas stockée |
| `DM_MESSAGE_UPDATE` | membres du MP (éphémère : la seule personne) | message à plat (`id`, `dm_id`, `content`, `embeds`, `app`) : un clic sur un composant de Nex met la fiche à jour sur place |
| `INTERACTION_MODAL_CREATE` | la personne | sans `guild_id` quand la fenêtre vient d’un MP |

Les commandes proposées dans un MP se relisent avec `GET /dms/{id}/commands` ; l’interface vide ce cache à chaque `APPLICATION_COMMANDS_UPDATE`.

## Messages programmés, salons Spoiler et salons Médias (J58a)

- `SCHEDULED_MESSAGE_CREATE` et `SCHEDULED_MESSAGE_UPDATE` ne vont qu’aux connexions de l’auteur du message programmé, avec le message programmé complet (forme de `GET /scheduled-messages/{id}` : `id`, `channel_id` et `guild_id` ou `dm_id`, `content`, `attachments`, `reply_to`, `mention_replied_user`, `silent`, `send_at`, `status`, `failure`, `message_id`, `created_at`, `updated_at`). `UPDATE` part à chaque modification, annulation, report dû au mode lent, envoi réussi (`status: "sent"`, `message_id`) ou échec (`status: "failed"`, `failure`). `SCHEDULED_MESSAGE_DELETE` (`{ id }`) part quand l’auteur retire de sa liste un message envoyé, annulé ou en échec. Ces trois événements ne sont jamais envoyés aux robots, quels que soient leurs intents.
- Le message produit à l’échéance est un `MESSAGE_CREATE` ou un `DM_MESSAGE_CREATE` ordinaire, avec les destinataires habituels.
- `CHANNEL_CREATE` et `CHANNEL_UPDATE` portent `default_spoiler` ; `kind` vaut `media` pour un salon Médias. `MESSAGE_CREATE` et les messages de l’API portent `spoiler: true` dans un salon Spoiler. `MESSAGE_UPDATE` porte aussi `spoiler: true` pour un message voilé (absent sinon), afin qu’un client qui ne garde pas le message en mémoire ne l’affiche pas en clair après une modification. `forwarded.spoiler: true` (dans `MESSAGE_CREATE`, `DM_MESSAGE_CREATE` et les messages de l’API) marque l’instantané d’un message voilé : `forwarded.content` est le texte brut, à ne pas afficher avant le choix du lecteur. `FORUM_UPDATE` porte `require_tag` ; `FORUM_POST_UPDATE` porte, dans un salon Médias, `cover`, `media_count` et `spoiler`.

## Super Réactions (J58b)

- `REACTION_ADD`, `REACTION_REMOVE`, `DM_REACTION_ADD` et `DM_REACTION_REMOVE` portent `burst` : `true` pour une Super Réaction, `false` sinon. Une réaction ordinaire et une Super Réaction du même emoji par la même personne produisent deux événements distincts ; le client met à jour `count_details` et `me_burst`. Les robots (intent `GUILD_REACTIONS` ou `DIRECT_MESSAGES`) reçoivent le champ.
- `GUILD_SUPER_REACTIONS_UPDATE` (membres du serveur ; intent `GUILDS` pour un robot) : `{ guild_id, per_hour, instance_limit, effective }`, après un `PUT /guilds/{id}/super-reactions`.
- L’éclat d’une Super Réaction n’est joué qu’à la réception d’un `REACTION_ADD` ou `DM_REACTION_ADD` en direct avec `burst: true`, jamais au chargement de l’historique ; il est coupé par `prefers-reduced-motion` et par le réglage Accessibilité « Réduire les animations ».

## Groupes inactifs, alertes de connexion et résumés (J58c)

- `READY` porte `online_alerts` : identifiants des amis que la personne a demandé à suivre (vide par défaut). `ONLINE_ALERTS_UPDATE` (`{ online_alerts }`, la liste complète) part vers les seules connexions de la personne après chaque ajout ou retrait, et après un retrait d’ami, un blocage ou une suppression de compte qui la modifie. La personne suivie ne reçoit jamais rien qui la concerne.
- `FRIEND_ONLINE` (`{ user_id }`) part vers les seules connexions de la personne qui suit, quand un ami suivi devient visible, sous les règles de `rest-api.md` (interrupteur général, Ne pas déranger, sourdine, une alerte par ami toutes les 10 minutes, reconnexion de moins de 2 minutes, démarrage du serveur). Le client regroupe les alertes reçues en 3 secondes, respecte le mode streamer et n’affiche rien si l’interrupteur est coupé sur cet appareil entre-temps.
- `DM_MESSAGE_CREATE` peut porter un message `group_event: "leave"` (départ d’un membre, `content` : son nom), vers les membres restants seulement. Le client l’affiche comme une ligne système, sans son, sans notification et sans non-lu ; un départ avec `?silent=true` n’émet que `DM_UPDATE` (liste des membres).
- `CHANNEL_SUMMARIES_UPDATE` (`{ guild_id, channel_id }`) part vers les membres qui voient le salon, après une création, une régénération, une suppression, un signalement compté, un retrait ou un changement de réglage qui touche les résumés du salon ; le client relit `GET /channels/{id}/summaries` si son tiroir « Sujets récents » est ouvert sur ce salon. Depuis J58-fix-c, il part aussi quand un résumé devient périmé : message couvert modifié (y compris par une application) ou supprimé (y compris par un modérateur, une purge par lot d’un membre ou d’un robot, un bannissement, l’expiration d’un message éphémère ou la conservation des messages) et suppression d’un compte cité ; le tiroir ouvert et le bandeau « Ce que vous avez manqué » relisent alors la liste et retirent le sujet. Désactiver les résumés du serveur l’émet pour chaque salon dont les résumés sont effacés, en plus de `GUILD_UPDATE` ; rendre l’IA de l’instance disponible ou indisponible (`PATCH /admin/instance-ai`) l’émet pour chaque salon qui a des résumés non périmés. La suppression d’un salon ou d’un serveur n’émet que `CHANNEL_DELETE` ou `GUILD_DELETE`, qui retirent le salon, son tiroir et son bandeau. `rcord-cli admin purge`, lancé hors du serveur, n’émet rien.
- `GUILD_UPDATE` porte `summaries_enabled` ; `CHANNEL_CREATE` et `CHANNEL_UPDATE` portent `summaries_disabled`, et `adult_summaries: true` sur un salon 18+ que le serveur a choisi de résumer.
- `CHANNEL_SUMMARIES_UPDATE`, `FRIEND_ONLINE` et `ONLINE_ALERTS_UPDATE` ne sont jamais envoyés aux robots, quels que soient leurs intents.

## Bilan de partie d’échecs (J58-HS-b)

- `CHESS_REVIEW_UPDATE` (`ChessReviewProgress` : `{ result_id, status, profile, depth, analyzed_plies, total_plies, algorithm, error?, updated_at }`) part vers les seules connexions des personnes qui ont lancé le bilan ou lu son état pendant le calcul : à chaque changement de statut (`queued`, `running`, `ready`, `failed`, `engine_unavailable`) et au plus toutes les 250 ms pendant l’analyse. `error` vaut `interrupted` (arrêt du serveur, ou bilan effacé pendant son calcul ou son attente, par exemple avec le compte supprimé d’un joueur ; depuis J58-fix-a, le moteur est alors interrompu tout de suite et la place libérée) ou `engine_failed` (moteur sans réponse après une relance). Depuis J58-fix-a, l’accès de chaque abonné est revérifié avant chaque envoi : une personne qui a quitté le serveur ou en a été exclue, qui a perdu `VIEW_CHANNEL` sur le salon de la partie, ou qu’un joueur a bloquée (ou qui a bloqué un joueur) ne reçoit plus rien et sort de la liste des abonnés ; une personne assise à la partie le reste. Le bilan lui-même se lit ensuite par `GET /activities/results/{result_id}/review`. Jamais envoyé aux robots, quels que soient leurs intents.

## Marketplace des mods (J59-HS-c)

- `MOD_REVOKED` (`{ id, manifest_id, class, name, reason, revoked_at, sha256 }`, `sha256` : les empreintes de toutes les versions du mod) part vers toutes les connexions de personnes quand un administrateur révoque un mod qui a été public ; pour un mod jamais publié, seulement vers les connexions de son auteur. Révoquer une seconde fois le même mod n’émet rien.
- Le client compare l’identifiant du mod, l’identifiant du manifeste et les empreintes avec ses mods installés, désactive ce qui correspond (thème éteint, pack désactivé, plugin en quarantaine définitive), le marque « Révoqué » et affiche une notification qui cite le motif. Les empreintes restent sur l’appareil (2 000 au plus) pour refuser le réimport du même fichier.
- Un appareil hors ligne au moment de la révocation la rattrape à sa connexion suivante : `READY` déclenche `POST /marketplace/sync`, une fois par minute au plus, quand l’appareil fait tourner un mod (plugin démarré, pack de sons lié, thème installé depuis le Marketplace) ou ouvre l’écran de modding.
- Jamais envoyé aux robots, quels que soient leurs intents.

## Ignorer une personne et demandes de messages (J63a)

- `READY` porte `ignored_user_ids` (les personnes ignorées par l’appelant) et `message_request_ids` (les conversations en attente ou ignorées de l’appelant). Une liste vide est absente, et les deux le sont toujours pour un robot.
- `USER_IGNORES_UPDATE` (`{ ignored_user_ids }`, la liste complète) part vers les seules connexions de la personne qui ignore, après chaque changement.
- `MESSAGE_REQUEST_UPDATE` (`{ dm_ids, status, request? }`) part vers les seules connexions de la personne qui reçoit. `status` vaut `pending`, `accepted` ou `ignored` ; `request` (même forme que `GET /users/@me/message-requests`) accompagne une demande qui a au moins un message. L’événement part aussi à l’ouverture de la conversation, sans `request`. Après un envoi, une modification ou une suppression, il part sans que la réponse faite à l’expéditeur l’attende : le temps de cette réponse ne dépend pas de l’état de la demande.
- Les événements sont filtrés par connexion, dans `crates/rcord-server/src/discretion.rs`, avant l’enregistrement pour `RESUME` : la personne qui ignore ne reçoit plus la frappe, les réactions, les invitations vocales ni les alertes de connexion de la personne ignorée ; ses présences arrivent sans activité, et un appel lancé par elle arrive par `CALL_UPDATE`, sans sonnerie ; la personne qui reçoit une demande ne reçoit aucun événement de la conversation en attente, hors `MESSAGE_REQUEST_UPDATE`.
- L’auteur d’une demande et une personne ignorée reçoivent les mêmes événements qu’avant J63a. Aucun de ces deux événements n’est envoyé aux robots, quels que soient leurs intents.

## Appels chiffrés (J62b)

- Opcode 21 (`Voice MLS Withdraw`) : voir `voice-e2ee.md`, section 3. Une session de robot l’ignore, comme les opcodes 17 à 20.
- `CHANNEL_CREATE`, `CHANNEL_UPDATE`, `GUILD_CREATE` et `READY` portent `voice_encrypted: true` sur un salon vocal réglé sur « Chiffré » (absent sinon). Le réglage vaut pour le prochain appel ; l’état de l’appel en cours est celui de `VOICE_STATE_UPDATE.encrypted`.
- `VOICE_SERVER_UPDATE.encrypted: true` dit à un robot que l’appel est chiffré : il garde sa place, ses paquets sont jetés et il n’en reçoit aucun.

## Salons 18+, compte protégé et Espace Famille (J63b)

- `READY.safety` : l’état de `GET /users/@me/safety`. Absent pour un robot.
- `USER_SAFETY_UPDATE` : le même objet, aux sessions du compte seulement.
- `FAMILY_UPDATE` : `{ link_id, ended }`, aux sessions des deux personnes du lien. Il ne porte aucune donnée : le client relit la route, qui répond 403 si le lien n’existe plus.
- Un salon qui devient 18+, un compte qui devient protégé, une confirmation donnée ou retirée agissent sur les sessions ouvertes sans les fermer. Le salon qui sort de la vue d’un compte protégé arrive en `CHANNEL_DELETE`, celui qui y revient en `CHANNEL_CREATE` ; une place vocale perdue est quittée comme pour une permission retirée. Les deux événements ne nomment que des salons que ses rôles lui ouvrent : un salon privé qu’il ne voyait pas n’est jamais cité.
- `CHANNEL_PERMISSIONS_SYNC`, envoyé quand la marque 18+ change, ne part qu’aux sessions qui voient le salon dans leur liste.
- `USER_SAFETY_UPDATE` est suivi, dans les serveurs du compte, des `VOICE_STATE_UPDATE` des participants devenus visibles ou invisibles.
- `AUDIT_LOG_ENTRY_CREATE` d’une entrée qui parle d’un salon 18+ ne part pas à un compte protégé.
- Une session sans confirmation d’âge reçoit les événements du salon lui-même (`CHANNEL_UPDATE`), jamais ceux de son contenu.
- Les activités d’un compte protégé ne partent qu’à ses amis ; statut et texte personnalisé restent inchangés.

## Candidatures et Guide du serveur (J64a)

- `MEMBER_APPLICATION_UPDATE` : l’état de sa propre candidature, aux sessions du candidat seulement, sans les réponses ni la personne qui a répondu.
- `GUILD_APPLICATIONS_UPDATE` : `{ guild_id, pending }`, aux membres qui peuvent examiner les candidatures. Ni nom, ni réponse : le client relit la route.
- `GUILD_GUIDE_UPDATE` : `{ guild_id }`, aux membres du serveur. `MEMBER_GUIDE_UPDATE` : `{ guild_id }`, aux sessions du membre dont une étape vient d’être cochée ou qui a masqué son guide. Aucun salon n’y est nommé.
- Aucun de ces événements n’est envoyé à un robot.
- Un candidat ne reçoit aucun autre événement du serveur : il n’en est pas membre. À l’approbation, il reçoit `GUILD_CREATE` comme pour une entrée ordinaire.

## Soutiens, styles de rôles et pages publiques (J64b)

- `GUILD_BOOSTS_UPDATE` : `{ guild_id }`, aux membres du serveur. Ni nom, ni nombre : le client relit `GET /guilds/{id}/boosts`.
- `GUILD_PUBLIC_WEB_UPDATE` : `{ guild_id }`, aux membres du serveur, quand un réglage de pages publiques change ou qu’un salon ouvert se ferme de lui-même (droits retirés, limite d’âge). Aucun salon n’y est nommé.
- `CHANNEL_UPDATE` porte `public_web: true` tant que le salon a une page publique, aux personnes qui voient ce salon.
- `GUILD_ROLE_CREATE` et `GUILD_ROLE_UPDATE` portent `style` et `color_secondary`.
- Les deux premiers événements ne sont envoyés à aucun robot.

## Statistiques du serveur (J65a)

- `GUILD_INSIGHTS_UPDATE` : `{ guild_id }`, aux seules personnes qui ont `MANAGE_GUILD` ou `VIEW_AUDIT_LOG`, quand le comptage commence, s’arrête ou change de durée de conservation. Aucun chiffre n’y paraît et aucun événement ne suit un relevé : le client relit `GET /guilds/{id}/insights`.

## AutoMod par l’IA (J65b)

- `GUILD_AUTOMOD_UPDATE` : `{ guild_id }`, aux seules personnes qui ont `MANAGE_GUILD`, quand une règle `ai_policy` est créée, changée ou supprimée, quand une alerte est notée ou reprise comme faux positif, et quand l’administrateur change l’IA de l’instance. `CHANNEL_SUMMARIES_UPDATE` part alors aussi pour chaque salon qui a des résumés, quand l’IA devient disponible ou non, change de moteur ou reçoit l’accord de l’administrateur. Aucun texte ni aucun verdict n’y paraît : le client relit `GET /guilds/{id}/automod/ai`. Jamais envoyé à un robot.
- `MESSAGE_UPDATE` porte `automod` quand l’alerte vient d’être notée ; absent, le client garde celui qu’il a. Un message supprimé après coup donne le `MESSAGE_DELETE` habituel.
- `automod` (alerte) gagne `deleted?`, `confidence?` (0 à 100), `reason?` (texte brut de l’IA, 200 caractères au plus), `message_id?` (le message existe encore) et `false_positive?`. `reason` et `message_id` manquent quand une personne qui lit le salon d’alertes ne peut pas voir le salon d’origine, comme l’extrait. Un robot sans l’intention `MESSAGE_CONTENT` ne reçoit ni `matched` ni `reason`.

## Applications personnelles (J66b)

| Événement | Destinataires | Charge utile |
| --- | --- | --- |
| `INTERACTION_CREATE` (commande personnelle) | robot visé, où que la commande soit lancée | `integration_type: "user_install"`, `locale`, `app_permissions: 0`, `channel_id`, puis `guild_id` (serveur) ou `context: "private_channel"` et `dm_id` (message privé, groupe). `user` et `data.resolved.users` : identité publique seulement ; jamais de `members`. Clic droit sur un message : `data.resolved.messages` porte son texte, sans fichier, embed ni réponse. `message` (clic sur un bouton) : ce que l’application avait écrit, sans adresse de fichier, un emoji de serveur ramené à `:nom:` ; ses fichiers n’ont jamais `sensitive`, et `spoiler` seulement quand leur nom (`SPOILER_`) ou sa mise en page les masque ; un voile demandé par `attachments[].spoiler` est appliqué, mais pas rendu, car il se confondrait avec celui du salon |
| `INTERACTION_REFUSED` | la personne qui a lancé la commande | `interaction_id`, `application_id`, `channel_id`, `reason` (`automod`, `permissions`, `timed_out`, `slowmode`, `participation`, `conversation`, `files`, `other`), `detail?` (message de la règle AutoMod). L’application, elle, reçoit 403 `40196` sans raison |
| `USER_APPLICATIONS_UPDATE` | tous les appareils de la personne | `{}` : une application installée, retirée, supprimée, ou dont les commandes ont changé ; le client relit `GET /users/@me/applications` et les commandes de la conversation ouverte |

- Aucun de ces deux derniers événements n’est envoyé à un robot.
- `MESSAGE_CREATE`, `DM_MESSAGE_CREATE` et leurs mises à jour portent `app.interaction.personal: true` : l’auteur du message est le robot, `app.interaction.user_id` la personne qui a lancé la commande. Une réponse visible d’elle seule porte `app.ephemeral: true`, comme avant.
- Le robot d’une application personnelle ne reçoit aucun autre événement du serveur ni de la conversation.
- Toute interaction porte désormais `integration_type` et `locale`.

Depuis J67a (composants v2) :

- `MESSAGE_CREATE`, `MESSAGE_UPDATE`, `DM_MESSAGE_CREATE` et `DM_MESSAGE_UPDATE` portent `flags: 32768` et `app.layout` pour un message mis en page par une application ; `flags` est absent quand il vaut 0. Un message classique garde les mêmes champs qu’avant.
- `content` est alors le texte lisible tiré des blocs : un client qui ne connaît pas `app.layout` l’affiche, avec les pièces jointes.
- Pour un robot sans l’intent `MESSAGE_CONTENT`, `app.layout` est retiré avec `content`, `attachments` et `app.embeds`.
- `INTERACTION_CREATE` d’un bouton de section est le même que celui d’un bouton de rangée ; `message.app.layout` y porte l’arbre.

## Robots sur plusieurs connexions (J67b)

Un robot présent dans beaucoup de serveurs peut ouvrir plusieurs connexions. Chacune est une part (« shard ») : elle reçoit les événements de ses serveurs, et aucune autre part ne les reçoit. Un robot qui n’envoie pas `shard` ne change pas : mêmes octets, mêmes codes de fermeture, mêmes limites.

### Ouvrir une part

`Identify` d’un robot : `{ "token": "Bot <jeton>", "intents"?: <masque>, "shard": [shard_id, num_shards] }`.

- `num_shards` va de 1 à 64 (`RCORD_BOT_MAX_SHARDS`, 1 à 256) ; `shard_id` va de 0 à `num_shards - 1`. `GET /api/v1/gateway/bot` conseille un nombre de parts.
- `READY` rappelle `shard`, et ne liste que les serveurs de la part : salons, présences, places vocales, emojis, règlements en attente. `application.sessions` compte les parts connectées du robot.
- Les droits d’une part sont ceux du robot, relus à chaque événement. Les intents valent pour une connexion : deux parts peuvent demander des intents différents.
- `shard` absent (ou `null`) : connexion simple. `[0, 1]` écrit en toutes lettres est une part, avec les règles des parts.

Formule, la même que chez Discord :

```
shard_id = (guild_id >> 22) % num_shards
```

`guild_id` est un entier de 64 bits : en JavaScript, `Number((BigInt(guildId) >> 22n) % BigInt(numShards))`. Les exemples de [sharding-vectors.json](sharding-vectors.json) sont vérifiés par le serveur et par les deux SDK.

### Quelle part reçoit quoi

Cette table est complète : un essai du serveur la compare au code, dans les deux sens. Tout événement absent d’ici n’est jamais envoyé à un robot.

<!-- bot-events:start -->
| Événement | Intention | Part |
| --- | --- | --- |
| `READY` | toujours | la connexion concernée |
| `RESUMED` | toujours | la connexion concernée |
| `VOICE_STATE_REFUSED` | toujours | la connexion concernée |
| `SESSIONS_REVOKED` | toujours | toutes les parts |
| `INTERACTION_CREATE` | toujours | la part du serveur |
| `VOICE_SERVER_UPDATE` | toujours | la part du serveur |
| `GUILD_CREATE` | `GUILDS` | la part du serveur |
| `GUILD_UPDATE` | `GUILDS` | la part du serveur |
| `GUILD_DELETE` | `GUILDS` | la part du serveur |
| `GUILD_ROLE_CREATE` | `GUILDS` | la part du serveur |
| `GUILD_ROLE_UPDATE` | `GUILDS` | la part du serveur |
| `GUILD_ROLE_DELETE` | `GUILDS` | la part du serveur |
| `GUILD_EMOJIS_UPDATE` | `GUILDS` | la part du serveur |
| `GUILD_STICKERS_UPDATE` | `GUILDS` | la part du serveur |
| `GUILD_SCREENING_UPDATE` | `GUILDS` | la part du serveur |
| `GUILD_ONBOARDING_UPDATE` | `GUILDS` | la part du serveur |
| `GUILD_SUPER_REACTIONS_UPDATE` | `GUILDS` | la part du serveur |
| `CHANNEL_CREATE` | `GUILDS` | la part du serveur |
| `CHANNEL_UPDATE` | `GUILDS` | la part du serveur |
| `CHANNEL_DELETE` | `GUILDS` | la part du serveur |
| `CHANNEL_OVERWRITE_UPDATE` | `GUILDS` | la part du serveur |
| `CHANNEL_OVERWRITE_DELETE` | `GUILDS` | la part du serveur |
| `CHANNEL_PERMISSIONS_SYNC` | `GUILDS` | la part du serveur |
| `CHANNEL_PINS_UPDATE` | `GUILDS` | la part du serveur |
| `THREAD_CREATE` | `GUILDS` | la part du serveur |
| `THREAD_UPDATE` | `GUILDS` | la part du serveur |
| `FORUM_UPDATE` | `GUILDS` | la part du serveur |
| `FORUM_POST_UPDATE` | `GUILDS` | la part du serveur |
| `GUILD_MEMBER_ADD` | `GUILD_MEMBERS` | la part du serveur |
| `GUILD_MEMBER_UPDATE` | `GUILD_MEMBERS` | la part du serveur |
| `GUILD_MEMBER_REMOVE` | `GUILD_MEMBERS` | la part du serveur |
| `GUILD_MEMBER_PROFILE_UPDATE` | `GUILD_MEMBERS` | la part du serveur |
| `GUILD_BAN_ADD` | `GUILD_MEMBERS` | la part du serveur |
| `GUILD_BAN_REMOVE` | `GUILD_MEMBERS` | la part du serveur |
| `VOICE_STATE_UPDATE` | `GUILD_VOICE_STATES` | la part du serveur |
| `STAGE_STATE_UPDATE` | `GUILD_VOICE_STATES` | la part du serveur |
| `VOICE_CHANNEL_STATUS_UPDATE` | `GUILD_VOICE_STATES` | la part du serveur |
| `MESSAGE_CREATE` | `GUILD_MESSAGES` | la part du serveur |
| `MESSAGE_UPDATE` | `GUILD_MESSAGES` | la part du serveur |
| `MESSAGE_DELETE` | `GUILD_MESSAGES` | la part du serveur |
| `MESSAGE_DELETE_BULK` | `GUILD_MESSAGES` | la part du serveur |
| `MESSAGE_CROSSPOSTED` | `GUILD_MESSAGES` | la part du serveur |
| `TYPING_START` | `GUILD_MESSAGES` | la part du serveur |
| `POLL_VOTE_UPDATE` | `GUILD_MESSAGES` | la part du serveur |
| `REACTION_ADD` | `GUILD_REACTIONS` | la part du serveur |
| `REACTION_REMOVE` | `GUILD_REACTIONS` | la part du serveur |
| `MESSAGE_REACTION_REMOVE_ALL` | `GUILD_REACTIONS` | la part du serveur |
| `DM_MESSAGE_CREATE` | `DIRECT_MESSAGES` | la part 0 |
| `DM_MESSAGE_UPDATE` | `DIRECT_MESSAGES` | la part 0 |
| `DM_MESSAGE_DELETE` | `DIRECT_MESSAGES` | la part 0 |
| `DM_PINS_UPDATE` | `DIRECT_MESSAGES` | la part 0 |
| `DM_REACTION_ADD` | `DIRECT_MESSAGES` | la part 0 |
| `DM_REACTION_REMOVE` | `DIRECT_MESSAGES` | la part 0 |
| `DM_UPDATE` | `DIRECT_MESSAGES` | la part 0 |
| `DM_DELETE` | `DIRECT_MESSAGES` | la part 0 |
<!-- bot-events:end -->

- « La part du serveur » : celle que donne la formule. Un événement sans serveur va à la part 0.
- `INTERACTION_CREATE` d’une application personnelle (`integration_type: "user_install"`) va à la part 0, même avec un `guild_id` : le robot n’est pas forcément dans ce serveur. Une interaction en message privé aussi.
- `SESSIONS_REVOKED` n’est pas montré au robot : il ferme chaque part, qui reçoit `Invalid Session`. Jeton remplacé, application supprimée, propriétaire suspendu : toutes les parts tombent.
- La modification du compte du robot (nom, avatar) n’est envoyée à aucune connexion de robot (`USER_UPDATE` leur est fermé).
- Part 0 absente : les messages privés arrivés pendant plus de 120 secondes ne sont pas rejoués, et une commande personnelle ou en message privé est refusée (`40041`). Les autres parts continuent. La même règle vaut pour chaque part et ses serveurs.
- « Robot hors ligne » se décide pour la part concernée : une commande dans un serveur dont la part est absente est refusée (`40041`), même si une autre part vit.

### Une seule connexion par part

- Une nouvelle connexion sur la même part remplace l’ancienne. Le serveur pose un repère dans la file des événements : tout ce qui le précède va à l’ancienne, tout ce qui le suit va à la nouvelle. L’ancienne reçoit ses derniers événements, puis se ferme en `4016`. Sa session ne se reprend plus : tant que la nouvelle connexion vit, son `Resume` est fermé en `4016` aussi.
- Deux copies du même robot lancées par erreur : la dernière à envoyer `Identify` garde la part, l’autre est fermée en `4016` et s’arrête. Une copie coupée du réseau pendant que l’autre prenait sa place ne la reprend pas à son retour (`4016`) ; si sa coupure a dépassé 120 secondes avant ce remplacement, le serveur ne la reconnaît plus, répond `Invalid Session`, et son nouvel `Identify` lui rend la part. Il reste donc une seule copie au plus. Si celle qui tient la part a perdu le réseau sans fermer sa connexion, le serveur la croit vivante 90 secondes au plus et refuse encore l’autre : relancez-en une.
- Un robot n’a qu’un `num_shards` à la fois. Tant qu’une connexion vit avec un autre nombre, ou sans `shard`, la nouvelle est refusée en `4017` : fermez les anciennes d’abord. Celles qui sont déjà coupées ne bloquent rien, et leur session ne se reprend plus.
- Une connexion sans `shard` est refusée en `4014` pendant que des parts vivent.
- `Resume` marche part par part : 120 secondes et 256 événements, rejoués une fois et dans l’ordre. Trop tard : `Invalid Session`, puis un nouvel `Identify`. Part tenue par une autre connexion : fermeture `4016`, sans nouvel `Identify`.

### Fermetures propres aux parts

| Code | Sens | Que faire |
| --- | --- | --- |
| `4013` | Départ trop rapproché, ou `session_start_limit` épuisé ; `retry_after=<s>` dans la raison | Attendre, puis recommencer |
| `4015` | `shard` refusé : mal formé, hors bornes, envoyé par une personne, ou accompagné d’un réglage que rcord ne suit pas (`compress: true`, `presence`, `large_threshold`) ; la raison dit lequel | Corriger, ne pas recommencer |
| `4016` | Une autre connexion a pris cette part, à l’instant ou pendant votre coupure (réponse au `Resume`) | Ne pas recommencer |
| `4017` | Le robot tient encore des connexions avec un autre `num_shards` ; `retry_after=<s>` | Fermer les anciennes, puis recommencer |
| `1013` | Plus de place pour les parts | Attendre, puis recommencer |

Les codes `4010` et `4011` de Discord ne sont pas repris : `4010` veut déjà dire « session en retard, reprenez ».

### Limites

- Départs : `max_concurrency` (2) par 5 secondes. Deux parts démarrent ensemble si leur `shard_id % max_concurrency` diffère. Seize parts demandent donc 35 secondes.
- `session_start_limit` : 1 000 `Identify` avec `shard` par robot et par 24 heures (15 fois le plafond de parts s’il est réglé plus haut). `Resume` ne compte pas, un départ refusé non plus. Le compte survit à une boucle de reconnexion et au remplacement du jeton ; il repart de zéro quand le serveur redémarre.
- Places : quatre fois le plafond de parts pour l’instance (256), deux fois (128) pour les robots d’un même propriétaire. Elles s’ajoutent aux places des personnes et n’en prennent aucune.
- Événements gardés pour `Resume` : les parts de l’instance se partagent 32 Mio (4 Mio au plus par part, 128 Kio quand les 256 places sont prises) ; au-delà, une part garde moins de 256 événements. Cette réserve est à part de celle des autres sessions (128 Mio) : des parts ouvertes ne raccourcissent la reprise de personne.
- 120 trames entrantes par minute, par part. Les limites REST valent pour le robot entier.

### Voix et présence

- L’opcode 4 s’envoie sur la part du serveur. Une autre part reçoit `VOICE_STATE_REFUSED` avec `40203`. `guild_id` et `channel_id` absents : le robot quitte les salons vocaux des serveurs de cette part.
- Quand une part se ferme, le robot quitte aussitôt les salons vocaux des serveurs de cette part, et d’eux seuls, comme un robot à une connexion. Une part reprise ou remplacée avant la chute de l’ancienne connexion garde ses places.
- Le robot est en ligne tant qu’une part vit ; une seule annonce à la première connexion et une à la dernière fermeture. L’opcode 3 règle la présence du robot entier : envoyez-le sur une seule part.
