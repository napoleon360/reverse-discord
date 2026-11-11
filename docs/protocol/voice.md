# Voix et média

Le serveur HTTP ne transporte pas l’audio. Depuis le jalon J3 (décision D1), la voix des clients web passe par le relais média `rcord-voice` (SFU WebRTC, ICE-lite et DTLS-SRTP sur un seul port UDP). Le pair-à-pair entre navigateurs reste en repli.

| Mode | Quand | Chemin du son |
| --- | --- | --- |
| `sfu` | `RCORD_VOICE_TOKEN_SECRET` est posé, `RCORD_VOICE_CONTROL_ADDR` désigne un `rcord-voice` qui répond, et le salon n’a pas déjà basculé en pair-à-pair | une `RTCPeerConnection` par client, vers le SFU |
| `p2p` | tous les autres cas | une `RTCPeerConnection` par paire de participants, signalisation par le gateway |

Le mode appartient au salon vocal. Le serveur le fixe à la première arrivée, d’après l’état du SFU à cet instant, et le garde tant que quelqu’un reste dans le salon : deux participants d’un même salon sont toujours dans le même mode, sans quoi ils ne s’entendraient pas. Quand le SFU devient injoignable en cours d’appel, la négociation suivante répond 503, le salon bascule en `p2p` et tous ses membres reçoivent `VOICE_MODE_UPDATE` ; il ne revient en `sfu` qu’une fois vidé.

Le protocole n’est pas celui de Discord : aucune connexion aux services Discord.

## Parcours d’un client web en mode SFU

1. `POST /api/v1/voice/join` avec `{ guild_id, channel_id }` inscrit l’utilisateur dans le salon, diffuse `VOICE_STATE_UPDATE` et renvoie `{ guild_id, channel_id, mode, endpoint, token, ssrc, participants, ice_servers }`. `mode` vaut `"sfu"` ou `"p2p"`. `token` est le jeton vocal à usage unique décrit plus bas ; `endpoint` (`RCORD_PUBLIC_HOST:RCORD_VOICE_PUBLIC_PORT`) n’est qu’indicatif, l’adresse réelle du SFU arrive dans la réponse SDP.
2. Le client crée une seule `RTCPeerConnection` (`bundlePolicy: "max-bundle"`), y ajoute la piste du micro (`sendonly` ou `sendrecv`) et un transceiver audio `recvonly` par autre participant, puis `createOffer` et `setLocalDescription`. Les `mid` ne sont connus qu’après `setLocalDescription`.
3. `POST /api/v1/voice/sfu` avec `{ token, sdp, subscriptions: [{ mid, user_id }] }` : `subscriptions` dit quel participant chaque transceiver `recvonly` doit recevoir. Réponse `{ session, sdp }` : `sdp` est la réponse du SFU (`a=ice-lite`, un candidat hôte unique, empreinte DTLS), à passer à `setRemoteDescription` ; `session` est la clé de session, à garder. Il n’y a pas d’échange de candidats ICE au fil de l’eau.
4. Un participant arrive : le client lui attribue un transceiver `recvonly` libre et envoie `POST /voice/sfu` avec `{ session, subscriptions }` sans `sdp` ; la réponse est `{ session, sdp: null }`. S’il n’a plus de transceiver libre, il en ajoute un et refait une offre complète `{ session, sdp, subscriptions }`. Une seule négociation à la fois.
5. Un participant s’en va : le transceiver qui le recevait devient libre, aucune requête n’est nécessaire (le SFU cesse d’y écrire). Le client ne supprime pas de transceivers : l’offre ne grossit qu’avec le nombre maximal de participants simultanés.
6. Micro coupé, sourdine : opcode 4 du gateway, comme avant. Le serveur transmet l’état au SFU, qui cesse de relayer le son d’un participant muet (`self_mute` ou `server_mute`) et de lui envoyer celui des autres s’il est en sourdine (`self_deaf` ou `server_deaf`).
7. Quitter : `POST /voice/leave` ou opcode 4 avec `channel_id: null`. Le serveur ferme la session SFU.

Réponses de `POST /voice/sfu` :

| Statut | Cause | Conduite du client |
| --- | --- | --- |
| 200 | réponse SDP ou abonnements appliqués | — |
| 400 | corps invalide ; utilisateur absent du salon ; salon en mode `p2p` ; refus du SFU (`invalid_token`, `token_mismatch`, `token_already_used`, `invalid_session`, `unknown_session`, `room_full`, `ssrc_conflict`, `invalid_sdp`, `offer_rejected`, `too_many_subscriptions`), le motif figurant dans le message | refaire `POST /voice/join` pour obtenir un jeton neuf, puis une offre complète ; ne pas appeler `/voice/leave` avant |
| 403 | jeton fourni mais faux, expiré, ou émis pour un autre utilisateur ou un autre salon | idem |
| 503 | SFU injoignable : le salon vient de basculer en `p2p` (`VOICE_MODE_UPDATE`) | refaire `POST /voice/join`, qui répond `mode: "p2p"` |

Limites : `sdp` de 1 à 98 304 octets ; 64 abonnements au plus ; `mid` imprimable de 1 à 32 octets. Les abonnements qui désignent l’utilisateur lui-même, un `mid` inconnu, une piste non audio ou un `mid` déjà cité sont ignorés.

Le client réagit aussi au gateway :

- son propre `VOICE_STATE_UPDATE` avec un autre `channel_id` (déplacement par un modérateur) : rejoindre ce salon par `POST /voice/join` puis une offre complète ;
- son propre `VOICE_STATE_UPDATE` avec `channel_id: null` (déconnexion par un modérateur, éviction) : raccrocher sans appeler `/voice/leave` ;
- `VOICE_MODE_UPDATE` pour son salon avec un mode différent du sien : refaire `POST /voice/join`.

## Relais média `rcord-voice`

- Bibliothèque WebRTC : `str0m` 0.25 en mode Sans-I/O, fonction `rust-crypto`. DTLS (`dimpl`), SRTP, SHA-1 et HMAC sont en Rust pur ; `rcgen`, qui génère le certificat DTLS, tire `aws-lc-sys`, compilé par le seul compilateur C de la plateforme (MSVC sous Windows) : ni OpenSSL, ni NASM, ni CMake, ni Clang.
- ICE-lite : le SFU ne répond qu’aux requêtes STUN du navigateur, qui reste l’agent contrôlant. DTLS 1.2, rôle passif ; Chrome a négocié `SRTP_AEAD_AES_256_GCM` lors de l’essai.
- Un seul port UDP (`RCORD_VOICE_BIND`, `0.0.0.0:50000` par défaut) pour STUN, DTLS, SRTP et SRTCP de tous les participants ; datagrammes de plus de 2048 octets ignorés.
- Une instance `str0m::Rtc` par participant. Un datagramme est attribué à une instance par `Rtc::accepts` : le `ufrag` ICE pour une requête STUN, puis l’adresse source une fois la paire de candidats validée. L’adresse est alors mémorisée et revérifiée à chaque paquet.
- Seul Opus est négocié. Le SFU déchiffre chaque trame, la recopie sans la décoder vers les sessions abonnées, puis la rechiffre pour chacune. Le routage passe par `RtpRouter` : pour chaque émetteur non muet, la liste des autres participants du salon qui ne sont pas en sourdine, recalculée à chaque arrivée, départ ou changement d’état.
- Quand un `mid` change de participant, l’horodatage RTP sortant est recalé pour rester continu (+960 par trame de 20 ms).
- Une session qui n’a pas établi DTLS en 30 secondes, ou dont l’ICE reste déconnecté plus de 10 secondes, est fermée. 64 participants au plus par salon.
- Toutes les secondes, `str0m` fournit le temps aller-retour et le taux de pertes descendant ; ils nourrissent l’estimateur de débit de `twcc.rs`, publié par `STATUS`. Le TWCC lui-même (rapports aux navigateurs, lecture des leurs) est traité par `str0m`.

Choix du candidat annoncé dans la réponse SDP, dans cet ordre : `RCORD_VOICE_PUBLIC_ADDR` (`ip:port`) ; sinon `RCORD_PUBLIC_HOST` s’il s’agit d’une adresse IP qui n’est ni de bouclage ni non spécifiée, avec `RCORD_VOICE_PUBLIC_PORT` (défaut : le port de `RCORD_VOICE_BIND`) ; sinon l’adresse de `RCORD_VOICE_BIND` si elle est précise ; sinon l’adresse IP de l’interface par défaut. Chrome n’émet pas depuis l’interface de bouclage : un candidat `127.0.0.1` ne convient qu’aux clients `str0m` des tests. Derrière un NAT, `RCORD_VOICE_PUBLIC_ADDR` doit être l’adresse publique dont le port UDP est redirigé vers le SFU.

## Canal de contrôle serveur ↔ SFU

`rcord-server` pilote `rcord-voice` par TCP : `RCORD_VOICE_CONTROL_BIND` côté SFU, `RCORD_VOICE_CONTROL_ADDR` côté serveur (`127.0.0.1:50001` par défaut des deux côtés ; vide côté serveur, le SFU est désactivé). Une connexion porte une requête et une réponse, chacune sur une ligne JSON terminée par `\n`, de 262 144 octets au plus.

Chaque ligne est une enveloppe `{ "at": <secondes Unix>, "body": "<message JSON>", "mac": "<64 caractères hexadécimaux>" }`. `mac` est le HMAC-SHA256 sous `RCORD_VOICE_TOKEN_SECRET` de la concaténation : contexte, longueur de la liaison (u64 big-endian), liaison, `at` (u64 big-endian), `body`. Une requête utilise le contexte `rcord.voice.control.request.v1` et une liaison vide ; une réponse, le contexte `rcord.voice.control.reply.v1` et pour liaison le `mac` de la requête, ce qui la lie à sa requête. Une enveloppe dont `at` s’écarte de plus de 30 secondes de l’horloge du destinataire, ou dont le `mac` ne correspond pas (comparaison en temps constant), est refusée : le SFU répond `ERROR` `unauthorized`, le serveur traite la réponse comme une absence de SFU.

Messages (`body`), avec un champ `op` :

| Requête | Champs | Réponse |
| --- | --- | --- |
| `OFFER` | `user_id`, `channel_id`, `token` ou `session`, `sdp`, `subscriptions`, `mute`, `deaf` | `ANSWER` `{ session, sdp }` |
| `SUBSCRIBE` | `user_id`, `channel_id`, `session`, `subscriptions` | `DONE` `{ applied }` |
| `STATE` | `user_id`, `channel_id`, `mute`, `deaf` | `DONE` `{ applied }` |
| `DISCONNECT` | `user_id`, `channel_id` facultatif | `DONE` `{ applied }` |
| `STATUS` | — | `STATUS` `{ participants: [{ user_id, channel_id, connected, mute, deaf, frames_in, frames_out, frames_dropped, downlink_kbps, rtt_ms }] }` |

Un refus prend la forme `{ "op": "ERROR", "reason": "…" }`.

`OFFER` avec `token` ouvre une session : le jeton doit être valide, non expiré, jamais présenté, et émis pour `user_id` et `channel_id` ; le SDP est accepté avant que le jeton ne soit consommé, si bien qu’une offre illisible ne le brûle pas. Une session existante du même utilisateur, quel que soit le salon, est fermée. `OFFER` avec `session` renégocie la session ouverte. `mute` et `deaf` portent l’état combiné (`self_*` ou `server_*`). `STATE` et `DISCONNECT` ne s’appliquent que si la session est dans `channel_id` : un ordre retardé ne peut pas fermer la session ouverte entre-temps dans un autre salon.

Le serveur envoie `STATE` et `DISCONNECT` dans l’ordre, par une file unique ; `OFFER`, `SUBSCRIBE` et `STATUS` attendent leur réponse (connexion en 0,8 s, réponse en 5 s). Il considère le SFU joignable s’il a obtenu une réponse authentifiée dans les cinq dernières secondes, et l’interroge par `STATUS` sinon.

## Jeton vocal

`/voice/join` exige un salon vocal de la guilde indiquée, l’appartenance à cette guilde et la permission `CONNECT`. Tant que `RCORD_VOICE_TOKEN_SECRET` est vide, `endpoint` et `token` valent `null` et le mode est `p2p`.

Le jeton est une chaîne de 138 caractères hexadécimaux minuscules :

| Octets | Contenu |
| --- | --- |
| 1 | version `01` |
| 8 + 8 + 8 | `user_id`, `guild_id`, `channel_id` (u64 big-endian) |
| 8 | `exp`, secondes Unix (u64 big-endian) |
| 4 | `ssrc` (u32 big-endian, jamais 0) |
| 32 | HMAC-SHA256 du secret sur `rcord.voice.token.v1` suivi des 37 octets précédents |

Le navigateur choisit lui-même ses SSRC : celui du jeton n’est plus qu’une clé de routage interne au SFU, unique parmi les sessions ouvertes (`ssrc_conflict` sinon).

La clé de session est la troncature à 16 octets (32 caractères hexadécimaux) de HMAC-SHA256, sous le secret, de `rcord.voice.session.v2`, du jeton, de l’instant de l’ouverture en millisecondes (8 octets) et d’un compteur de sessions (8 octets).

Configuration partagée par `rcord-server` et `rcord-voice` :

- `RCORD_VOICE_TOKEN_SECRET` : vide (SFU désactivé) ou au moins 32 octets ; le serveur refuse de démarrer avec une valeur plus courte. Il signe les jetons et le canal de contrôle.
- `RCORD_VOICE_TOKEN_TTL_SECS` : durée de validité d’un jeton, 10 à 3600 secondes, 120 par défaut.

Les jetons déjà admis ne sont retenus qu’en mémoire : après un redémarrage du SFU, un jeton non expiré est de nouveau accepté.

## Repli pair-à-pair

1. `POST /voice/join` répond `mode: "p2p"`, `participants` (membres déjà dans le salon qui ont une connexion gateway ouverte) et `ice_servers` (`RCORD_STUN_SERVERS`).
2. Chaque client ouvre une `RTCPeerConnection` par autre participant. Dans chaque paire, seul le membre d’identifiant le plus petit envoie l’offre, par le gateway (opcode 12, `Voice Signal`) : à son arrivée, ou quand un membre d’identifiant plus grand entre dans le salon ; il rappelle au bout de 6 secondes sans connexion, cinq fois au plus. Le destinataire répond, puis les deux côtés échangent leurs candidats ICE par le même opcode. Le serveur ne relaie un signal qu’entre deux membres inscrits dans le même salon vocal. Format et limites : `gateway.md`, section « Voix ».
3. Mute et sourdine : opcode 4.
4. Le serveur retire l’état vocal quand la dernière connexion gateway de l’utilisateur se ferme. Le client web refait de lui-même `POST /voice/join` dès que son gateway est rétabli.

`RCORD_STUN_SERVERS` : au plus quatre URL `stun:` ou `stuns:` séparées par des virgules, vide par défaut. Sans serveur STUN, seuls des clients du même réseau local se joignent. Il n’y a pas de relais TURN.

Le maillage ouvre une connexion par paire de participants et convient aux salons de deux ou trois personnes. `server_mute` et `server_deaf` n’y sont appliqués que par les clients : celui qui est visé coupe son micro ou son écoute, les autres coupent sa piste.

## Modération vocale

`PATCH /api/v1/guilds/{guild_id}/voice-states/{user_id}` (voir `rest-api.md`) rend muet, met en sourdine, déplace ou déconnecte un participant. `server_mute` et `server_deaf` sont enregistrés sur le membre (migration `0010`) et s’appliquent de nouveau à chaque arrivée dans un salon vocal de la guilde, jusqu’à ce qu’un modérateur les lève. Le serveur prévient aussitôt le SFU : `STATE` pour mute et sourdine, `DISCONNECT` pour un déplacement ou une déconnexion.

Un membre qui perd `VIEW_CHANNEL` ou `CONNECT` dans le salon où il se trouve (réglage de salon, rôle modifié, supprimé, attribué ou retiré, transfert de propriété) en est retiré automatiquement : `VOICE_STATE_UPDATE` avec `channel_id: null` et fermeture de sa session SFU.

## Sécurité

- Tout le média est chiffré par DTLS-SRTP entre chaque navigateur et le SFU. Le chiffrement est de saut en saut : le SFU déchiffre et rechiffre chaque trame, il pourrait donc l’écouter.
- Le canal de contrôle est authentifié et lié requête par requête, mais pas chiffré : les SDP qu’il porte contiennent les identifiants ICE et l’empreinte DTLS. Il doit rester sur l’interface de bouclage ou un réseau privé.
- L’ouverture d’une session exige le jeton à usage unique ; la renégociation et les abonnements exigent la clé de session, transmise au client par HTTPS (Caddy) et jamais sur le port UDP.
- Une requête STUN n’est acceptée que si son `ufrag` et son intégrité correspondent à la session ; un paquet DTLS ou SRTP n’est accepté que depuis l’adresse validée par ICE.
- `server_mute` et `server_deaf` sont imposés par le SFU en mode `sfu`, seulement par les clients en mode `p2p`.

## Changements de protocole du jalon J3

1. Le SFU parle WebRTC (ICE-lite, DTLS-SRTP). Le protocole UDP en clair (paquets `JOIN`, `LEAVE`, `MUTE`, `PING`, RTP non chiffré, feedback TWCC lu par le SFU) est supprimé.
2. `POST /voice/join` renvoie `mode`. Nouvelle route `POST /voice/sfu`.
3. `VOICE_STATE_UPDATE` gagne `server_mute` et `server_deaf` ; `GUILD_CREATE` gagne `voice_states` ; nouvel événement `VOICE_MODE_UPDATE`.
4. Nouvelle permission `DEAFEN_MEMBERS` (bit 16) et route de modération `PATCH /guilds/{guild_id}/voice-states/{user_id}`.
5. Nouveaux réglages : `RCORD_VOICE_CONTROL_BIND` et `RCORD_VOICE_PUBLIC_ADDR` (SFU), `RCORD_VOICE_CONTROL_ADDR` (serveur).
