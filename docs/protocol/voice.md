# Voix et média

Le serveur HTTP ne transporte pas l’audio. Deux chemins existent, par décision d’architecture arrêtée le 11 novembre 2026 :

- **Clients web (interface Svelte)** : WebRTC en pair-à-pair, une connexion par paire de participants, chiffrée par le navigateur (DTLS-SRTP). Ce chemin n’utilise pas le SFU et fonctionne sans `RCORD_VOICE_TOKEN_SECRET`. Voir « Voix web ».
- **Clients natifs** : le SFU UDP `rcord-voice`, qui ne parle ni ICE ni DTLS-SRTP et n’est donc pas joignable depuis un navigateur. Voir « SFU UDP » et les sections suivantes.

Raison du partage : un navigateur n’émet de l’audio que sur une connexion ICE + DTLS-SRTP, et l’ajouter au SFU demandait une dépendance native lourde, écartée pour ne pas fragiliser la compilation locale.

## Voix web (pair-à-pair)

1. `POST /api/v1/voice/join` avec `{ guild_id, channel_id }` inscrit l’utilisateur dans le salon, diffuse `VOICE_STATE_UPDATE` et renvoie notamment :
   - `participants` : identifiants des membres déjà dans le salon qui ont une connexion gateway ouverte ;
   - `ice_servers` : URL STUN à passer à `RTCPeerConnection` (`RCORD_STUN_SERVERS`).
2. Le nouvel arrivant ouvre une `RTCPeerConnection` par participant et lui envoie une offre par le gateway (opcode 12, `Voice Signal`). Le destinataire répond, puis les deux côtés échangent leurs candidats ICE par le même opcode. Le serveur ne relaie un signal qu’entre deux membres inscrits dans le même salon vocal. Format des trames et limites : `gateway.md`, section « Voix ».
3. Mute et sourdine sont publiés par `Voice State Update` (opcode 4). Quitter : le même opcode avec `channel_id: null`, ou `POST /api/v1/voice/leave`.
4. Le serveur retire l’état vocal quand la dernière connexion gateway de l’utilisateur se ferme. Le client web refait alors de lui-même `POST /voice/join` dès que son gateway est rétabli.

Configuration : `RCORD_STUN_SERVERS`, liste d’au plus quatre URL `stun:` ou `stuns:` séparées par des virgules, vide par défaut. Sans serveur STUN, seuls des clients du même réseau local se joignent. Il n’y a pas de relais TURN : deux clients derrière des NAT stricts ne se connecteront pas.

Limites : le maillage ouvre une connexion par paire de participants et vise donc les petits salons ; aucun plafond n’est imposé. Le partage d’écran de l’interface reste un aperçu local, il n’est pas transmis.

## SFU UDP

1. `POST /api/v1/voice/join` avec `{ guild_id, channel_id }` → `{ endpoint, token, guild_id, channel_id, ssrc, participants, ice_servers }`. `endpoint` et `token` valent `null` quand `RCORD_VOICE_TOKEN_SECRET` est vide.
2. Le client parle à `rcord-voice` sur un seul port UDP (défaut 50000) : contrôle JSON, RTP et feedback RTCP y sont multiplexés.
3. Codec audio : Opus 48 kHz, trames 10–20 ms, FEC + DTX. Le RTP circule en clair : ni ICE, ni DTLS-SRTP ne sont implémentés.
4. Le SFU recopie les paquets RTP par SSRC, sans transcodage.
5. Le SFU estime le débit descendant de chaque pair par TWCC et le renvoie dans `PONG`.
6. Vidéo (V2+, non implémentée) : H.264 matériel côté émetteur, simulcast, NACK / PLI.

Le protocole n’est pas celui de Discord : aucune connexion aux services Discord.

## Jeton vocal

`/voice/join` exige un salon vocal de la guilde indiquée, l’appartenance à cette guilde et la permission `CONNECT`. Tant que `RCORD_VOICE_TOKEN_SECRET` est vide, `endpoint` et `token` valent `null` : seule la voix pair-à-pair des clients web est disponible.

Le jeton est une chaîne de 138 caractères hexadécimaux minuscules :

| Octets | Contenu |
| --- | --- |
| 1 | version `01` |
| 8 + 8 + 8 | `user_id`, `guild_id`, `channel_id` (u64 big-endian) |
| 8 | `exp`, secondes Unix (u64 big-endian) |
| 4 | `ssrc` (u32 big-endian, jamais 0) |
| 32 | HMAC-SHA256 du secret sur `rcord.voice.token.v1` suivi des 37 octets précédents |

Configuration partagée par `rcord-server` et `rcord-voice` :

- `RCORD_VOICE_TOKEN_SECRET` : vide (SFU désactivé : aucun jeton émis, tout `JOIN` refusé) ou au moins 32 octets ; le serveur refuse de démarrer avec une valeur plus courte.
- `RCORD_VOICE_TOKEN_TTL_SECS` : durée de validité, 10 à 3600 secondes, 120 par défaut.

`rcord_voice::signaling::TokenValidator` vérifie la signature et l’expiration. Le SFU l’appelle à chaque `JOIN` et refuse un jeton qui a déjà ouvert une session. Les jetons déjà admis ne sont retenus qu’en mémoire : après un redémarrage du SFU, un jeton non expiré est de nouveau accepté.

## Démultiplexage du port UDP

Le SFU ignore tout datagramme de plus de 2048 octets et classe les autres sur leurs deux premiers octets :

| Premier octet | Second octet | Traitement |
| --- | --- | --- |
| `{` | indifférent | paquet de contrôle JSON, 512 octets au plus |
| version 2 (deux bits de poids fort `10`) | 205 | feedback RTCP |
| version 2 | autre | RTP |

Tout le reste est ignoré. Un type de charge RTP 72 à 76 est refusé (plage RTCP) ; le type 77 avec le bit marqueur donne un second octet 205 et est donc lu comme du RTCP.

## Paquets de contrôle

Un objet JSON par datagramme, avec un champ `op`. La réponse part vers l’adresse source du paquet.

| Requête | Champs | Réponse |
| --- | --- | --- |
| `JOIN` | `token` | `{"op":"JOINED","channel_id":"…","ssrc":…,"peers":…,"session":"…"}` |
| `LEAVE` | `session` | `{"op":"LEFT"}` |
| `MUTE` | `session`, `mute` et `deaf` facultatifs | `{"op":"MUTED","mute":…,"deaf":…}` |
| `PING` | `session` | `{"op":"PONG","now_ms":…,"estimate_kbps":…,"layer":"…"}` |

Un refus prend la forme `{"op":"ERROR","reason":"…"}`. Un JSON illisible ou un `op` inconnu est ignoré sans réponse.

### JOIN

`{"op":"JOIN","token":"<jeton vocal>"}`

| `reason` | Cause |
| --- | --- |
| `invalid_token` | signature fausse, jeton expiré ou mal formé, secret vide côté SFU |
| `room_full` | le salon compte déjà 64 pairs |
| `address_in_use` | l’adresse source porte déjà la session d’un autre utilisateur ; le jeton n’est pas consommé |
| `token_already_used` | le jeton a déjà ouvert une session |
| `ssrc_conflict` | le SSRC du jeton appartient déjà à un pair d’une autre adresse, même muet ; le jeton n’est pas consommé et peut être représenté |

En cas de succès, le jeton est consommé, la session que le même utilisateur aurait déjà ouverte depuis cette adresse ou dans ce salon est fermée, puis le SFU répond `JOINED` :

- `channel_id`, `ssrc` : valeurs du jeton ; `channel_id` est une chaîne décimale, comme tous les identifiants du protocole ;
- `peers` : nombre de pairs du salon, nouveau venu compris ;
- `session` : clé de session, 32 caractères hexadécimaux minuscules (128 bits).

La clé de session est propre à la session. C’est la troncature à 16 octets de HMAC-SHA256, sous `RCORD_VOICE_TOKEN_SECRET`, de `rcord.voice.session.v1`, du jeton, de l’adresse source (IPv6 ou IPv4 mappée, 16 octets), du port (2 octets), de l’instant du `JOIN` en millisecondes (8 octets) et d’un compteur de sessions (8 octets).

Un `JOIN` rejoué depuis la même adresse pour le même utilisateur, le même salon et le même SSRC renvoie de nouveau `JOINED` avec la même clé : le client peut retransmettre son `JOIN` tant que le jeton n’a pas expiré.

### LEAVE, MUTE, PING

Ces trois paquets portent la clé reçue dans `JOINED` :

```json
{"op":"LEAVE","session":"<clé>"}
{"op":"MUTE","session":"<clé>","mute":true}
{"op":"PING","session":"<clé>"}
```

- Aucune session pour l’adresse source : le paquet est ignoré sans réponse.
- Champ `session` absent ou différent de la clé de la session (comparaison en temps constant) : réponse `{"op":"ERROR","reason":"invalid_session"}`. Le paquet n’a aucun effet sur le salon, les routes, l’état `mute` / `deaf` ni le délai d’inactivité.

`MUTE` : `mute` coupe le relais du RTP émis par le pair, `deaf` retire le pair des destinataires. Un champ omis garde sa valeur courante ; la réponse `MUTED` donne l’état résultant.

`PING` répond :

- `now_ms` : horloge du SFU, millisecondes Unix ;
- `estimate_kbps` : estimation du débit descendant vers ce pair, entre 64 et 20000, 1000 à l’ouverture de la session ;
- `layer` : `high` à partir de 4000 kbit/s, `mid` à partir de 1200, `low` en dessous. La valeur est indicative : le SFU ne filtre aucune couche simulcast.

Une session sans `PING`, `MUTE`, `JOIN` rejoué ni RTP valide pendant 30 secondes est fermée (contrôle toutes les 5 secondes).

## RTP

Un paquet RTP n’est relayé que si son SSRC est celui du jeton et s’il vient de l’adresse de la session. Il part vers les autres pairs du salon qui ne sont pas `deaf` ; le RTP d’un pair `mute` est écarté. Le paquet est recopié tel quel, à l’exception du numéro de séquence TWCC décrit ci-dessous.

## Estimation de débit (TWCC)

### Extension d’en-tête

L’identifiant est fixe, sans négociation SDP : `rcord_proto::voice::TRANSPORT_CC_EXTENSION_ID` vaut `3`. L’extension suit `http://www.ietf.org/id/draft-holmer-rmcat-transport-wide-cc-extensions-01` : en-tête d’extension à un octet de la RFC 8285 (profil `0xBEDE`), élément d’identifiant 3 et de longueur 2, valeur u16 big-endian.

L’émetteur place l’élément avec une valeur quelconque. Pour chaque destinataire, le SFU réécrit ces deux octets avec le compteur propre à ce destinataire (0 à l’ouverture de sa session, +1 par paquet, retour à 0 après 65535) et retient numéro, instant d’envoi et taille des 1024 derniers paquets. Un paquet sans cet élément, ou dont l’extension utilise un autre profil, est relayé tel quel et n’entre pas dans l’estimation.

### Feedback

Le destinataire renvoie, sur le même port, un paquet RTCP RTPFB (type 205) de format 15, seul ou en tête de son datagramme :

| Octets | Contenu |
| --- | --- |
| 1 | version 2, bit de bourrage, FMT = 15 |
| 1 | type = 205 |
| 2 | longueur en mots de 32 bits, moins un |
| 4 | SSRC de l’émetteur du feedback : le SSRC de sa session |
| 4 | SSRC média, ignoré |
| 2 | numéro de séquence de base |
| 2 | nombre d’états de paquets, de 1 à 1024 |
| 3 | temps de référence, unités de 64 ms |
| 1 | compteur de feedback, ignoré |
| 2 × n | blocs d’états |
| variable | deltas de réception, puis bourrage |

Blocs d’états acceptés :

- plage : bit de poids fort 0, symbole sur 2 bits, longueur sur 13 bits ;
- vecteur à 1 bit : bits de poids fort `10`, 14 symboles (0 non reçu, 1 reçu avec petit delta) ;
- vecteur à 2 bits : bits de poids fort `11`, 7 symboles.

Symboles : 0 non reçu, 1 reçu avec petit delta (1 octet non signé), 2 reçu avec delta large ou négatif (2 octets signés), 3 réservé. Les deltas sont en unités de 250 µs, le premier par rapport au temps de référence, chacun des suivants par rapport au paquet reçu précédent.

Le feedback est écarté en entier s’il vient d’une adresse sans session, si le SSRC de l’émetteur n’est pas celui de la session, s’il est tronqué, si sa longueur déclarée dépasse le datagramme, s’il annonce 0 ou plus de 1024 états, si l’un des états annoncés porte un symbole réservé ou si un autre format que 15 est annoncé (NACK compris). Il ne prolonge pas la session.

Pour chaque paquet reçu retrouvé dans l’historique du pair, le SFU fournit à l’estimateur l’instant d’envoi, l’instant d’arrivée reconstruit et la taille. Les paquets signalés non reçus alimentent le taux de perte, appliqué au plus une fois par seconde et sur au moins 20 états. Chaque paquet n’est compté qu’une fois, même si le feedback est répété.

## Sécurité

- `JOIN` est authentifié par le jeton signé ; `LEAVE`, `MUTE` et `PING` par la clé de session. Une adresse source usurpée ne suffit donc plus à fermer une session, à la rendre muette ou à la maintenir en vie par `PING`.
- La clé de session circule en clair, dans `JOINED` puis dans chaque paquet de contrôle. Elle protège contre un tiers qui usurpe une adresse sans voir le trafic, pas contre un tiers placé sur le chemin.
- Un `JOIN` émis depuis l’adresse d’une session existante n’est accepté que pour le même utilisateur ; pour un autre, il est refusé (`address_in_use`). Détenir un jeton valide et usurper une adresse ne permet donc pas de fermer la session d’autrui.
- Le RTP et le feedback RTCP ne sont ni chiffrés ni authentifiés : il n’y a pas de SRTP. Ils ne sont autorisés que par le couple adresse source + SSRC. Qui usurpe l’adresse d’un pair et connaît son SSRC peut injecter de l’audio en son nom, fausser son estimation de débit ou, par du RTP, maintenir sa session ouverte ; qui observe le chemin peut écouter.
- Ces réserves ne concernent que le SFU. La voix web est chiffrée de bout en bout entre navigateurs par DTLS-SRTP ; le serveur n’en voit que la signalisation.

## Changements de protocole du 11 novembre 2026

Un client écrit contre la version précédente doit être adapté sur trois points :

1. **`POST /voice/join` ne répond plus 503 quand le secret vocal est vide.** Il répond 200 avec `endpoint: null` et `token: null`. La réponse gagne `participants` et `ice_servers`, et l’appel inscrit désormais l’utilisateur dans le salon côté serveur (`POST /voice/leave` l’en retire).
2. **Les paquets de contrôle du SFU portent une clé de session.** `JOINED` renvoie `session` ; `LEAVE`, `MUTE` et `PING` sans cette clé sont refusés par `invalid_session`. `mute` et `deaf` deviennent facultatifs dans `MUTE`, `PONG` gagne `estimate_kbps` et `layer`, et `JOIN` peut répondre `address_in_use`.
3. **La voix des clients web ne passe pas par le SFU.** Elle suit le parcours pair-à-pair décrit plus haut ; `endpoint` et `token` ne servent qu’aux clients natifs.
