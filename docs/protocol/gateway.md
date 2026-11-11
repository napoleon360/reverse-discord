# Gateway WebSocket

URL : `GET /gateway` (WSS derrière Caddy).

| Opcode | Nom | Sens |
| --- | --- | --- |
| 0 | Dispatch | S → C |
| 1 | Heartbeat | bidirectionnel |
| 2 | Identify | C → S (`token`) |
| 3 | Presence Update | C → S (`status`) |
| 4 | Voice State Update | C → S (`guild_id`, `channel_id`, `self_mute`, `self_deaf`, `self_stream`) |
| 6 | Resume | C → S (`token`, `session_id`, `seq`) |
| 7 | Reconnect | S → C |
| 9 | Invalid Session | S → C (`d` = reprise possible, toujours `false` pour l’instant) |
| 10 | Hello | S → C (`heartbeat_interval`) |
| 11 | Heartbeat ACK | S → C |
| 12 | Voice Signal | C → S (`user_id`, `kind`, puis `sdp` ou `candidate`) |
| 13 | Voice Speaking | C → S (`speaking`) |

Trame JSON : `{ "op", "d", "s", "t" }`. `s` est le numéro de séquence de la session : chaque `Dispatch` envoyé au client porte le suivant, à partir de 1 pour `READY`.

## Cycle de session

1. Le serveur envoie `Hello` dès l’ouverture.
2. Le client doit envoyer `Identify` (ou `Resume`) avec un jeton de session valide dans les 10 secondes. Sans cela, ou avec un jeton inconnu, révoqué ou expiré, le serveur envoie `Invalid Session` (`d: false`) puis ferme la connexion. Un `Heartbeat` ne prolonge pas ce délai.
3. Après `READY`, le serveur revérifie le jeton toutes les 60 secondes : une déconnexion (`POST /auth/logout`) ou une expiration ferme le socket avec `Invalid Session`.
4. `Heartbeat` reçoit toujours `Heartbeat ACK`. Le serveur ne coupe pas encore une connexion qui n’en envoie pas.
5. `Resume` rejoue dans l’ordre les `Dispatch` de séquence supérieure à `seq`, puis envoie `RESUMED`. La session reste reprenable 120 secondes après la coupure et garde les 256 derniers événements ; au-delà, ou pour une session inconnue, le serveur répond `Invalid Session` sans fermer et le client doit refaire `Identify`. Huit sessions au plus par utilisateur.

Limites : une trame ou un message de plus de 64 Kio ferme la connexion ; `RCORD_MAX_WS_CONNECTIONS` connexions simultanées au plus (HTTP 503 au-delà).

## Présence

`Presence Update` (`status` : `online`, `idle`, `dnd` ou `offline`) change le statut de l’utilisateur, 5 changements au plus par 10 secondes. Le statut choisi est conservé entre deux connexions : un utilisateur `dnd` qui se reconnecte redevient `dnd`, un utilisateur `offline` (invisible) reste invisible. Les autres membres voient `offline` tant qu’aucune connexion n’est ouverte ; `PRESENCE_UPDATE` est diffusé à la première connexion, à chaque changement et à la fermeture de la dernière connexion. Il part vers chaque guilde de l’utilisateur et, avec `guild_id: null`, vers chacun de ses amis.

## Voix

Les clients web échangent l’audio directement entre eux (WebRTC, une connexion par paire de participants) ; le gateway ne transporte que la signalisation.

1. `POST /api/v1/voice/join` inscrit l’utilisateur dans le salon et renvoie `participants`, les membres déjà présents qui ont une connexion gateway ouverte.
2. Le nouvel arrivant envoie à chacun un `Voice Signal` `{ "user_id": <destinataire>, "kind": "offer", "sdp": … }`. Le destinataire répond par `kind: "answer"`, et les deux côtés s’échangent leurs candidats ICE avec `kind: "candidate"` (`candidate`, `sdp_mid`, `sdp_mline_index`). Une nouvelle offre du même pair remplace la connexion précédente.
3. Le serveur ne relaie un signal que si l’émetteur et le destinataire sont inscrits dans le même salon vocal ; il arrive au destinataire seul, en `VOICE_SIGNAL`, avec l’identifiant de l’émetteur dans `user_id`. Sont ignorés sans réponse : un signal vers soi-même, un `sdp` vide ou de plus de 32 Kio, un candidat de plus de 2 Kio, et tout signal au-delà de 600 par 10 secondes.
4. `Voice State Update` avec le `channel_id` du salon courant publie `self_mute`, `self_deaf` et `self_stream` (partage d’écran en cours) ; avec `channel_id: null` il quitte le salon, comme `POST /api/v1/voice/leave`. 30 mises à jour au plus par 10 secondes.
5. L’état vocal est retiré quand la dernière connexion gateway de l’utilisateur se ferme ; un client qui se reconnecte doit refaire `POST /voice/join`. Un état créé sans aucune connexion gateway est retiré au bout de 60 à 90 secondes.

6. `Voice Speaking` `{ "speaking": true | false }` signale que l’utilisateur parle ou se tait ; le serveur le rediffuse à la guilde en `VOICE_SPEAKING`. Il est ignoré hors d’un salon vocal, pour `speaking: true` quand `self_mute` est actif, et au-delà de 60 par 10 secondes. `self_stream` n’indique que l’état du partage : le flux vidéo n’est pas transporté.

Ce maillage convient aux petits salons : chaque participant ouvre une connexion vers chacun des autres.

## Événements dispatch

Un événement de guilde n’est envoyé qu’aux connexions identifiées dont l’utilisateur est membre de cette guilde (appartenance mise en cache 30 secondes par connexion). `GUILD_CREATE`, `VOICE_SIGNAL`, `FRIEND_UPDATE` et `DM_MESSAGE_CREATE` ne sont envoyés qu’aux connexions de leurs destinataires.

| Événement | Destinataires | Charge utile |
| --- | --- | --- |
| `READY` | la connexion | `session_id`, `resume_gateway_url`, `user` (`id`, `username`), `guilds`, `channels` (tous les salons de ces guildes), `presences` (membres visibles et connectés, par guilde), `voice_states` |
| `RESUMED` | la connexion | objet vide |
| `GUILD_CREATE` | l’utilisateur qui crée ou rejoint la guilde | `guild` (`id`, `name`, `owner_id`), `channels` |
| `CHANNEL_CREATE` | guilde | `id`, `guild_id`, `name`, `kind`, `parent_id`, `position` |
| `MESSAGE_CREATE` | guilde | `id`, `channel_id`, `guild_id`, `author_id`, `content`, `reply_to` |
| `MESSAGE_UPDATE` | guilde | `id`, `channel_id`, `guild_id`, `content` |
| `MESSAGE_DELETE` | guilde | `id`, `channel_id`, `guild_id` |
| `PRESENCE_UPDATE` | guilde, amis | `user_id`, `guild_id` (`null` pour un ami), `status` |
| `VOICE_STATE_UPDATE` | guilde | `guild_id`, `channel_id` (`null` = a quitté), `user_id`, `self_mute`, `self_deaf`, `self_stream` |
| `VOICE_SPEAKING` | guilde | `guild_id`, `channel_id`, `user_id`, `speaking` |
| `REACTION_ADD`, `REACTION_REMOVE` | guilde | `guild_id`, `channel_id`, `message_id`, `user_id`, `emoji` |
| `CHANNEL_PINS_UPDATE` | guilde | `guild_id`, `channel_id`, `message_id`, `pinned` |
| `FRIEND_UPDATE` | chaque utilisateur concerné | `user` (l’autre utilisateur), `kind` (`null` = relation supprimée), `status` pour un ami |
| `DM_MESSAGE_CREATE` | chaque destinataire du salon privé | `channel` (`id`, `is_group`, `name`, `recipients`), `message` (`id`, `dm_id`, `author_id`, `content`, `edited`) |
| `VOICE_SIGNAL` | le pair visé | `guild_id`, `channel_id`, `user_id` (émetteur), `kind`, puis `sdp` ou `candidate`, `sdp_mid`, `sdp_mline_index` |
