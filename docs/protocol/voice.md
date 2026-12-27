# Voix et média

Le serveur HTTP ne transporte l’audio et la vidéo que par son relais WebSocket de repli (section « Repli par WebSocket »). Depuis le jalon J3 (décision D1), la voix des clients web passe par le relais média `rcord-voice` (SFU WebRTC, ICE-lite et DTLS-SRTP sur un seul port UDP) ; depuis J4, le partage d’écran et la caméra empruntent le même chemin (section « Vidéo »). Le pair-à-pair entre navigateurs reste en repli, pour la voix seulement ; quand ni le SFU ni le pair-à-pair ne passent, et pour toute vidéo en mode `p2p`, le média emprunte le relais WebSocket de `rcord-server` (section « Repli par WebSocket »).

| Mode | Quand | Chemin du son |
| --- | --- | --- |
| `sfu` | `RCORD_VOICE_TOKEN_SECRET` est posé, `RCORD_VOICE_CONTROL_ADDR` désigne un `rcord-voice` qui répond, et le salon n’a pas déjà basculé en pair-à-pair | une `RTCPeerConnection` par client, vers le SFU |
| `p2p` | tous les autres cas | une `RTCPeerConnection` par paire de participants, signalisation par le gateway |

Le mode appartient au salon vocal. Le serveur le fixe à la première arrivée, d’après l’état du SFU à cet instant, et le garde tant que quelqu’un reste dans le salon : deux participants d’un même salon sont toujours dans le même mode, sans quoi ils ne s’entendraient pas. Quand le SFU devient injoignable en cours d’appel, la négociation suivante répond 503, le salon bascule en `p2p` et tous ses membres reçoivent `VOICE_MODE_UPDATE` ; il ne revient en `sfu` qu’une fois vidé.

Le protocole n’est pas celui de Discord : aucune connexion aux services Discord.

## Parcours d’un client web en mode SFU

1. `POST /api/v1/voice/join` avec `{ guild_id, channel_id }` inscrit l’utilisateur dans le salon, diffuse `VOICE_STATE_UPDATE` et renvoie `{ guild_id, channel_id, mode, endpoint, token, ssrc, participants, ice_servers }`. `mode` vaut `"sfu"` ou `"p2p"`. `token` est le jeton vocal à usage unique décrit plus bas ; `endpoint` (`RCORD_PUBLIC_HOST:RCORD_VOICE_PUBLIC_PORT`) n’est qu’indicatif, l’adresse réelle du SFU arrive dans la réponse SDP. Depuis J19, un salon dont `user_limit` est atteint répond 403 avec le code `40032`, sauf pour un membre déjà présent et pour qui a `MOVE_MEMBERS` (voir `rest-api.md`).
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
| 400 | corps invalide ; utilisateur absent du salon, entré depuis un autre appareil, ou sorti avant la réponse du SFU (sa session y est alors fermée) ; salon en mode `p2p` ; refus du SFU (`invalid_token`, `token_mismatch`, `token_already_used`, `invalid_session`, `unknown_session`, `room_full`, `ssrc_conflict`, `invalid_sdp`, `offer_rejected`, `too_many_subscriptions`), le motif figurant dans le message | refaire `POST /voice/join` avec `returning: true` pour obtenir un jeton neuf, puis une offre complète ; ne pas appeler `/voice/leave` avant |
| 403 | jeton fourni mais faux, expiré, ou émis pour un autre utilisateur ou un autre salon | idem |
| 503 | SFU injoignable : le salon vient de basculer en `p2p` (`VOICE_MODE_UPDATE`) | refaire `POST /voice/join` avec `returning: true`, qui répond `mode: "p2p"` |

Limites : `sdp` de 1 à 98 304 octets ; 64 abonnements au plus (audio et vidéo confondus) ; deux publications vidéo au plus, une par source, déclarées seulement avec une offre `sdp` ; `mid` imprimable de 1 à 32 octets. Les abonnements qui désignent l’utilisateur lui-même, un `mid` inconnu, un `mid` dont le type (audio ou vidéo) ne correspond pas à l’abonnement ou un `mid` déjà cité sont ignorés, de même qu’un second abonnement au même couple (utilisateur, source).

## Vidéo : partage d’écran et caméra (J4)

Un participant peut publier deux pistes vidéo en plus de sa piste Opus : `screen` (partage d’écran ou de fenêtre) et `camera`. Le SFU ne décode ni ne transcode jamais la vidéo : VP8 (préféré) ou H.264 sont encodés et décodés par les navigateurs, le SFU recopie les trames.

1. **Permission.** `PATCH /api/v1/voice/state` avec `{ self_stream?: bool, self_video?: bool }` active ou coupe l’écran ou la caméra. Activer l’un des deux exige `STREAM` (bit 14) dans le salon vocal (avec `VIEW_CHANNEL` et `CONNECT`) : 403 sinon. `STREAM` ne fait pas partie des permissions de départ du rôle « tout le monde » : il s’accorde par un rôle ou un réglage de salon ; le propriétaire et les administrateurs l’ont. Le serveur diffuse `VOICE_STATE_UPDATE` (`self_stream`, `self_video`) et prévient le SFU (`STATE` avec `stream` et `video`). L’opcode 4 porte aussi ces deux drapeaux ; il ne peut en activer un que si `STREAM` est accordé, sinon le drapeau garde sa valeur. Un déplacement dans un autre salon les remet à `false`, une perte de `STREAM` aussi (même réconciliation que pour `VIEW_CHANNEL` et `CONNECT`).
2. **Publication.** Le client ajoute un transceiver vidéo `sendonly` par source, en simulcast : trois encodages `rid` `low`, `mid`, `high`. Profil 1080p30 : 360p à 300 kbit/s, 720p à 2,5 Mbit/s, 1080p à 6 Mbit/s ; profil 720p30 : 360p à 300 kbit/s, 720p à 2,5 Mbit/s, `high` inactif. L’offre complète déclare `publications: [{ mid, source }]` à `POST /voice/sfu`. Le SFU accepte le simulcast (`a=simulcast:recv low;mid;high`) et ne relaie la vidéo d’une source que si le serveur l’y autorise (`stream` pour l’écran, `video` pour la caméra) : sinon les trames sont comptées comme écartées. Couper le partage remplace la piste par `null` sans renégociation.
3. **Abonnement sélectif.** Un spectateur ajoute un transceiver vidéo `recvonly` par flux regardé (réutilisé ensuite comme les transceivers audio) et le déclare dans `subscriptions` : `{ mid, user_id, source: "screen" | "camera", quality: "auto" | "720p30" | "1080p30" }` (`quality` vaut `auto` par défaut). Le SFU n’écrit la vidéo d’un émetteur que vers les spectateurs abonnés à ce couple (émetteur, source) : un membre qui ne regarde pas un flux n’en reçoit aucun paquet. Arrêter de regarder, c’est renvoyer ses abonnements sans ce flux (`POST /voice/sfu` avec `session` et sans `sdp`) : la réception RTP s’arrête aussitôt. Changer de qualité, c’est renvoyer le même abonnement avec une autre `quality`. Plusieurs partages simultanés dans un salon sont routés indépendamment.
4. **Choix de la couche.** Pour chaque spectateur, `1080p30` vise la couche `high`, `720p30` la couche `mid`, `auto` la couche que donne l’estimation de débit descendant de ce spectateur (`select_layer` : `high` dès 4 000 kbit/s, `mid` dès 1 200, `low` sinon). La cible est ensuite bornée aux couches que l’émetteur envoie réellement (vues depuis moins de 2 s et non suspendues) : la plus haute qui ne dépasse pas la cible, sinon la plus basse disponible. Le changement de couche n’a lieu que sur une image clé de la nouvelle couche ; d’ici là, l’ancienne continue d’être relayée, avec un horodatage recalé pour rester continu (+3 000 à 90 kHz).
5. **Images clés (PLI).** Le SFU envoie un PLI à l’émetteur, sur la couche visée, dès qu’un spectateur s’abonne, change de qualité ou de couche, et répète la demande toutes les 500 ms tant que l’image clé n’est pas arrivée. Un PLI (ou FIR) émis par un spectateur est relayé à l’émetteur pour la couche que reçoit ce spectateur, au plus une fois par 500 ms et par couche.
6. **Pertes (NACK) et congestion (TWCC).** `str0m` tient un tampon d’émission vidéo et retransmet sur demande NACK (RTX quand il est négocié) ; il émet aussi les NACK et les rapports TWCC vers les navigateurs émetteurs, ce qui règle leur propre estimation de débit montant et l’activation des couches simulcast. Côté descendant, l’estimation de bande passante de `str0m` (TWCC) est activée sur chaque session et nourrit `downlink_kbps` ; à défaut, l’estimateur de `twcc.rs` alimenté par les rapports de réception prend le relais.

Le client choisit VP8 puis H.264 (avec RTX) par `setCodecPreferences` sur ses transceivers vidéo ; le SFU accepte les deux. En mode `p2p`, la vidéo ne passe jamais de navigateur à navigateur : elle emprunte le relais WebSocket de `rcord-server` (section « Repli par WebSocket »), en VP8 et en une seule qualité.

`POST /voice/join` remet toujours `self_stream` et `self_video` à `false` (arrivée, retour après une coupure, déplacement). Un client qui diffusait et rentre dans un salon redemande ses drapeaux par `PATCH /voice/state` avant de republier ses pistes ; un refus 403 (pas de `STREAM` dans ce salon) met fin au partage.

Le client réagit aussi au gateway :

- son propre `VOICE_STATE_UPDATE` avec un autre `channel_id` (déplacement par un modérateur) : rejoindre ce salon par `POST /voice/join` avec `returning: true`, puis une offre complète ;
- son propre `VOICE_STATE_UPDATE` avec `channel_id: null` (déconnexion par un modérateur, éviction) : raccrocher sans appeler `/voice/leave` ;
- ces deux événements valent aussi pendant l’entrée, avant que le micro soit ouvert : le serveur annonce la place avant de répondre à `POST /voice/join`, donc un départ reçu après cette annonce ferme le micro sans refaire de `join`, et un déplacement est suivi ;
- `VOICE_MODE_UPDATE` pour son salon avec un mode différent du sien : refaire `POST /voice/join` avec `returning: true`.

## Relais média `rcord-voice`

- Bibliothèque WebRTC : `str0m` 0.25 en mode Sans-I/O, fonction `rust-crypto`. DTLS (`dimpl`), SRTP, SHA-1 et HMAC sont en Rust pur ; `rcgen`, qui génère le certificat DTLS, tire `aws-lc-sys`, compilé par le seul compilateur C de la plateforme (MSVC sous Windows) : ni OpenSSL, ni NASM, ni CMake, ni Clang.
- ICE-lite : le SFU ne répond qu’aux requêtes STUN du navigateur, qui reste l’agent contrôlant. DTLS 1.2, rôle passif ; Chrome a négocié `SRTP_AEAD_AES_256_GCM` lors de l’essai.
- Un seul port UDP (`RCORD_VOICE_BIND`, `0.0.0.0:50000` par défaut) pour STUN, DTLS, SRTP et SRTCP de tous les participants ; datagrammes de plus de 2048 octets ignorés.
- Une instance `str0m::Rtc` par participant. Un datagramme est attribué à une instance par `Rtc::accepts` : le `ufrag` ICE pour une requête STUN, puis l’adresse source une fois la paire de candidats validée. L’adresse est alors mémorisée et revérifiée à chaque paquet.
- Codecs négociés : Opus pour l’audio, VP8 et H.264 pour la vidéo. Le SFU déchiffre chaque trame, la recopie sans la décoder vers les sessions abonnées, puis la rechiffre pour chacune. Le routage audio passe par `RtpRouter` : pour chaque émetteur non muet, la liste des autres participants du salon qui ne sont pas en sourdine, recalculée à chaque arrivée, départ ou changement d’état. La vidéo a deux tables `RtpRouter` de plus, une par source, qui ne listent pour chaque émetteur autorisé que les spectateurs abonnés à cette source ; la décision de couche se fait sans allocation sur ce chemin.
- Quand un `mid` change de participant ou de couche, l’horodatage RTP sortant est recalé pour rester continu (+960 par trame audio de 20 ms, +3 000 par image à 90 kHz).
- Une session qui n’a pas établi DTLS en 30 secondes, ou dont l’ICE reste déconnecté plus de 10 secondes, est fermée. 64 participants au plus par salon.
- Toutes les secondes, `str0m` fournit le temps aller-retour et le taux de pertes descendant ; ils nourrissent l’estimateur de débit de `twcc.rs`. L’estimation TWCC de `str0m` (`twcc_kbps`) a priorité sur lui quand elle existe ; l’une ou l’autre est publiée par `STATUS` (`downlink_kbps`) et sert au choix automatique de couche. Le TWCC lui-même (rapports aux navigateurs, lecture des leurs) est traité par `str0m` : l’analyseur de rapports TWCC bruts de `twcc.rs` ne reçoit rien en production, `str0m` ne livrant pas le RTCP déchiffré.
- Toutes les 60 secondes, si une session est ouverte, le SFU journalise sa charge (participants, salons, routes audio, écran et caméra). `rcord-voice status`, lancé avec la même configuration, interroge un SFU en marche par le canal de contrôle (`STATUS`) et imprime la réponse en JSON.

Choix du candidat annoncé dans la réponse SDP, dans cet ordre : `RCORD_VOICE_PUBLIC_ADDR` (`ip:port`) ; sinon `RCORD_PUBLIC_HOST` s’il s’agit d’une adresse IP qui n’est ni de bouclage ni non spécifiée, avec `RCORD_VOICE_PUBLIC_PORT` (défaut : le port de `RCORD_VOICE_BIND`) ; sinon l’adresse de `RCORD_VOICE_BIND` si elle est précise ; sinon l’adresse IP de l’interface par défaut. Chrome n’émet pas depuis l’interface de bouclage : un candidat `127.0.0.1` ne convient qu’aux clients `str0m` des tests. Derrière un NAT, `RCORD_VOICE_PUBLIC_ADDR` doit être l’adresse publique dont le port UDP est redirigé vers le SFU.

## Canal de contrôle serveur ↔ SFU

`rcord-server` pilote `rcord-voice` par TCP : `RCORD_VOICE_CONTROL_BIND` côté SFU, `RCORD_VOICE_CONTROL_ADDR` côté serveur (`127.0.0.1:50001` par défaut des deux côtés ; vide côté serveur, le SFU est désactivé). Une connexion porte une requête et une réponse, chacune sur une ligne JSON terminée par `\n`, de 262 144 octets au plus.

Chaque ligne est une enveloppe `{ "at": <secondes Unix>, "body": "<message JSON>", "mac": "<64 caractères hexadécimaux>" }`. `mac` est le HMAC-SHA256 sous `RCORD_VOICE_TOKEN_SECRET` de la concaténation : contexte, longueur de la liaison (u64 big-endian), liaison, `at` (u64 big-endian), `body`. Une requête utilise le contexte `rcord.voice.control.request.v1` et une liaison vide ; une réponse, le contexte `rcord.voice.control.reply.v1` et pour liaison le `mac` de la requête, ce qui la lie à sa requête. Une enveloppe dont `at` s’écarte de plus de 30 secondes de l’horloge du destinataire, ou dont le `mac` ne correspond pas (comparaison en temps constant), est refusée : le SFU répond `ERROR` `unauthorized`, le serveur traite la réponse comme une absence de SFU. Depuis S5, le serveur ajoute à chaque message un champ `once`, tiré au hasard ; le SFU garde le `mac` des ordres reçus pendant 60 secondes et refuse un ordre déjà entendu (`ERROR` `repeated`, ou `unauthorized` pour l’ouverture d’un flux de robot). Un message sans `once`, envoyé par un serveur antérieur, est accepté comme avant ; un SFU antérieur ignore le champ.

Messages (`body`), avec un champ `op` :

| Requête | Champs | Réponse |
| --- | --- | --- |
| `OFFER` | `user_id`, `channel_id`, `token` ou `session`, `sdp`, `subscriptions`, `publications`, `mute`, `deaf`, `stream`, `video` | `ANSWER` `{ session, sdp }` |
| `SUBSCRIBE` | `user_id`, `channel_id`, `session`, `subscriptions` | `DONE` `{ applied }` |
| `STATE` | `user_id`, `channel_id`, `mute`, `deaf`, `stream`, `video` | `DONE` `{ applied }` |
| `DISCONNECT` | `user_id`, `channel_id` et `session` facultatifs | `DONE` `{ applied }` |
| `STATUS` | — | `STATUS` `{ participants, rooms }` |
| `SESSIONS` | — | `SESSIONS` `{ sessions }` |

Un abonnement vaut `{ mid, user_id }` pour l’audio et `{ mid, user_id, source, quality }` pour la vidéo ; une publication vaut `{ mid, source }`. `publications`, `stream` et `video` sont facultatifs (`[]` et `false`). Dans `STATUS`, chaque participant porte `user_id`, `channel_id`, `connected`, `mute`, `deaf`, `frames_in`, `frames_out`, `frames_dropped`, `downlink_kbps`, `rtt_ms`, `twcc_kbps`, `stream`, `video`, `video_frames_in`, `video_frames_out`, `keyframe_requests` (PLI envoyés à ce participant), `nacks` (NACK reçus de ce participant pour les flux que le SFU lui envoie), `publishing` (`[{ source, layers }]`, couches reçues) et `watching` (`[{ user_id, source, quality, layer, target, frames }]`) ; chaque salon porte `channel_id`, `participants`, `packets_forwarded`, `packets_dropped` et `packets_lost`. Refus propre à la vidéo : `too_many_publications`. Dans `SESSIONS`, chaque session WebRTC ouverte porte `user_id`, `channel_id` et `session`, de la plus ancienne à la plus récente, 2 000 au plus (`SFU_SESSIONS_LISTED_MAX`) ; les flux des robots n’y figurent pas.

Un refus prend la forme `{ "op": "ERROR", "reason": "…" }`.

`OFFER` avec `token` ouvre une session : le jeton doit être valide, non expiré, jamais présenté, et émis pour `user_id` et `channel_id` ; le SDP est accepté avant que le jeton ne soit consommé, si bien qu’une offre illisible ne le brûle pas. Une session existante du même utilisateur, quel que soit le salon, est fermée. `OFFER` avec `session` renégocie la session ouverte. `mute` et `deaf` portent l’état combiné (`self_*` ou `server_*`). `STATE` et `DISCONNECT` ne s’appliquent que si la session est dans `channel_id` : un ordre retardé ne peut pas fermer la session ouverte entre-temps dans un autre salon. `DISCONNECT` avec `session` ne ferme que la session qui porte cette clé : le serveur s’en sert pour la réponse d’une offre qu’il refuse, sans toucher à une session ouverte depuis.

Le serveur envoie `STATE` et `DISCONNECT` dans l’ordre, par une file unique ; `OFFER`, `SUBSCRIBE`, `STATUS` et `SESSIONS` attendent leur réponse (connexion en 0,8 s, réponse en 5 s). Il considère le SFU joignable s’il a obtenu une réponse authentifiée dans les cinq dernières secondes, et l’interroge par `STATUS` sinon.

### Un chemin média suit une occupation

Une occupation est la présence d’un compte dans un salon vocal, de son entrée à son départ. Une nouvelle entrée en ouvre une autre, même dans le même salon, sauf un second `POST /voice/join` du même appareil dans le salon où il est assis, qui prolonge l’occupation en cours. Règles à respecter pour tout chemin qui porte du son ou des images :

- **Un chemin n’existe que pour une occupation en cours.** `rcord-server` retient les clés de session que le SFU lui a rendues pendant l’occupation (`VoiceRegistry::adopt_relay_session`) et refuse toute autre clé. Le numéro d’occupation reste dans le processus du serveur : il ne part ni au client, ni au SFU, ni dans le journal.
- **Une place n’existe qu’après une lecture réussie de tous ses droits.** `gateway/voice_round.rs` est le seul endroit qui les lit, pour toutes les portes (entrée, déplacement, appel, robot, relais WebSocket, conférence, partage, voix prioritaire) et pour tout ce qui est déjà ouvert : session de l’appareil, accès au salon ou à l’appel, exclusion, limite de places, parole, partage, voix prioritaire, rôle de conférence. Trois réponses : accordé, refusé, illisible. Avant cette lecture, une entrée n’est qu’une demande : ni place, ni annonce, ni jeton, ni clé du groupe chiffré (MLS). Les droits lus sont gardés dans la place comme des plafonds : le registre refuse lui-même un partage ou une voix prioritaire sans le droit.
- **Un seul tour lit tous les droits du vocal.** Une tâche unique lit à la fois, dans une même transaction et avec un nombre fixe de requêtes, les droits de tout ce qui attend : places, demandes d’entrée, billets de retour, connexions gateway, liens de secours, spectateurs d’un tableau blanc et joueurs d’une activité. Le nombre de requêtes ne dépend ni du nombre de places, ni du nombre de serveurs. Un tour commence 25 ms après la fin du précédent quand quelque chose attend ; sinon, tout est relu toutes les 30 secondes. Si la tâche s’arrête, elle repart seule, et ce qui était à relire l’est toujours.
- **Une lecture dépassée n’accorde rien.** Toute écriture qui touche un droit marque les places et les demandes concernées dès qu’elle est enregistrée, avant la suite de la requête et même si cette suite échoue. Une lecture commencée avant la marque est dépassée. Une entrée ou un déplacement attend alors le tour suivant, 10 secondes au plus, puis reçoit 503. Une place déjà confirmée ne gagne rien d’une lecture dépassée ; un droit que deux lectures de suite ont vu perdu lui est retiré, même si toutes deux sont dépassées. Une demande qui modifie l’état est menée à son terme même si le client coupe la connexion avant la réponse (`hardening::finish_mutations`).
- **Un droit retiré cesse d’agir en trois lectures au plus.** Avec T la durée d’une lecture, un retrait fait par une route agit au plus tard 3 T + 50 ms après son enregistrement, quels que soient le nombre de places, de connexions, de serveurs et d’écritures ; il est d’ordinaire appliqué en une ou deux lectures. Une lecture dure quelques millisecondes sur un ordinateur de bureau ; sur un Raspberry Pi 4, un retrait courant est estimé à 0,1 seconde (calculé, non mesuré). Les routes qui expulsent, déconnectent ou révoquent n’attendent pas ce tour : elles ferment la place elles-mêmes. S’y ajoutent une lecture par tranche de 300 billets de retour, spectateurs, joueurs et demandes en attente, et 30 secondes au plus pour une écriture faite hors du serveur (ligne de commande) ou par un nettoyage périodique. Une personne n’a jamais plus de 8 demandes en attente (429 au-delà) et ne passe pas deux fois devant une autre. La réponse d’une route qui change des droits attend que le changement soit appliqué, 5 secondes au plus.
- **Une donnée abîmée ne touche que ceux qui en dépendent.** Une valeur indéchiffrable rend illisibles les seules places qui en ont besoin. Quand une page de la base ne se lit plus, le tour est refait par moitiés jusqu’à isoler les personnes concernées, qui sont ensuite lues à part ; pendant cette recherche, un retrait ailleurs peut prendre jusqu’à 3 × (2 T + 1 seconde).
- **Illisible n’est ni un refus ni un accord.** Une porte répond 503, code `50005`, avec `Retry-After`, après deux lectures manquées ou 10 secondes : rien n’est donné, et la place déjà tenue ne bouge pas (déplacement par un modérateur compris). Une place dont la relecture échoue garde ce qui a été confirmé et reste due : elle est relue après 0,25 s, puis de plus en plus rarement, 10 secondes au plus, jusqu’à une lecture réussie. Le serveur écrit une ligne dans son journal au début et une à la fin.
- **Une place confirmée vaut pour une durée.** Quand 90 secondes ont passé depuis la dernière lecture réussie d’une place **et** qu’au moins trois lectures espacées de 10 secondes ont échoué depuis (les siennes, ou celles de tout le serveur quand plus aucune n’aboutit), la place est **suspendue** : tous ses chemins se ferment (session SFU, relais WebSocket, lien d’un robot), les autres reçoivent l’annonce d’un départ, l’appareil perd sa feuille dans le groupe chiffré (MLS) et ne reçoit plus aucune clé. La place reste réservée : elle compte dans la limite du salon, et le salon, son mode, la conférence et l’appel sont gardés. Une lecture de plus de 15 secondes est abandonnée et compte comme un échec. Une seule lecture très lente, un processus figé ou une horloge qui saute ne suffisent donc pas. Un droit retiré pendant que la base est illisible cesse d’agir au plus tard environ 115 secondes après la dernière lecture réussie. Les spectateurs d’un tableau blanc et les joueurs d’une activité sans place vocale sont sortis après le même délai. Une connexion gateway aussi est fermée après ce délai, une seconde plus tard, pour que la suspension soit annoncée d’abord.
- **Le retour est automatique.** Dès qu’une lecture réussit, chaque place suspendue est relue, huit à la fois. Accordé : la personne reçoit `VOICE_RIGHTS_UPDATE` avec `ready` et son client refait `POST /voice/join` avec `returning: true`, donc repasse par la porte commune ; un robot connecté est rassis par le serveur et reçoit un nouveau `VOICE_SERVER_UPDATE`. Refusé : la place est finie, avec la raison. Une place dont le client ne revient pas est invitée une seconde fois après 30 secondes, puis rendue après 30 autres. Une invitation à laquelle la base, redevenue illisible, n’a pas laissé répondre ne compte pas : la place reste gardée et la personne est invitée de nouveau dès que ses droits se lisent. Qui quitte, est expulsé ou est révoqué pendant la suspension ne revient pas. Quand la connexion gateway d’un appareil assis se ferme parce que sa session ne peut plus être relue, `suspended` lui est envoyé juste avant la fermeture, et sa place est gardée de la même façon. Les activités vocales en cours ne sont pas rendues.
- **Revenir n’est pas entrer.** Un client qui refait `POST /voice/join` sans que la personne l’ait demandé (lien perdu, gateway rétabli, déplacement, changement de mode, `ready`) envoie `returning: true`. Le serveur décide seul, car une annonce peut arriver au client après la coupure de son lien, ou pendant celle de son gateway. Sa réponse est non, sauf dans ces cas :
  - l’appareil tient toujours la place, même suspendue : il la retrouve là où elle est ; `channel_id` de la réponse peut différer de celui de la demande après un déplacement ;
  - la place a pris fin par une **coupure** : le serveur a gardé un **billet de retour** (la personne, l’appareil, le salon ou l’appel), et cet appareil s’en sert une fois ;
  - le serveur vient de redémarrer et avait **écrit cette place** avant l’arrêt (voir « Les places survivent à un redémarrage ») : l’appareil inscrit y retrouve son billet, pendant les 5 minutes qui suivent le démarrage. Les droits sont relus comme pour tout retour.

  Dans tous les autres cas : 409, code `40159`. Le client ferme le micro, le partage et la caméra, le dit à la personne et n’appelle pas `/voice/leave`, qui mettrait fin à la place d’un autre appareil. Un clic de la personne suffit pour rentrer, si ses droits le permettent. Quand la connexion gateway tombe pendant que le retour est lu, la réponse est 503, code `50005`, et la même demande peut être refaite : ce n’est jamais un refus.
- **Seule une coupure donne un billet de retour.** Il y a trois coupures : la dernière connexion gateway de la personne se ferme ; une place sans aucune connexion gateway est retirée par le balayage ; une place suspendue est rendue faute de réponse à ses invitations. Une suspension n’est pas une fin : la place est gardée.
- **Une fin décidée pour une personne efface son billet**, qu’elle soit présente ou coupée à ce moment-là :
  - où que mène le billet : raccrocher, demander soi-même une entrée, même refusée faute de droits, prendre une place depuis n’importe quel appareil, voir son compte désactivé ou supprimé ;
  - si le billet mène à ce serveur : le quitter, en être expulsé ou banni, y être exclu temporairement, y être déconnecté par un modérateur ;
  - si le billet mène à cet appel privé : le refuser depuis un autre appareil, quitter le groupe ou en être retiré, bloquer l’autre personne ou être bloqué par elle ;
  - si le billet est celui de cet appareil : sa révocation.

  La fin d’un lieu efface les billets qui y mènent : salon ou serveur supprimé, appel privé que sa dernière personne présente quitte autrement que par une coupure. Une place retirée à une personne présente, par un modérateur ou parce qu’un droit est perdu, ne donne pas de billet.
- **Un serveur qui ne sait rien d’une personne ne la laisse pas revenir seule.** Sans place, sans billet et sans ligne écrite avant l’arrêt, la réponse est 409, code `40159` : un clic suffit pour rentrer. La mise à jour qui apporte la table `voice_places` part d’une table vide : au premier démarrage qui suit, chaque personne en vocal rentre d’un clic, une fois.
- **Un billet n’accorde aucun droit.** Les droits sont relus à chaque retour : un droit perdu pendant la coupure (`CONNECT` retiré, par exemple) donne 403 et efface le billet. Le tour commun relit aussi les droits de qui détient un billet : s’il les trouve perdus, le billet est effacé, et le retour répond 409 même si le droit a été rendu depuis. Un droit retiré puis rendu en moins de trois lectures peut ne pas être vu. Une base illisible n’efface aucun billet. Déconnecter un membre coupé, dont le billet mène à ce serveur, efface ce billet et répond comme pour un membre présent ; il en va de même pour une place suspendue, qui prend fin. S’il n’a ni place ni billet dans ce serveur, la réponse est 400. Le déplacer pendant qu’il est coupé répond 400, code `40165` : son billet reste, et il pourra être déplacé à son retour. Une entrée choisie qui prend fin avant d’être confirmée (coupure, départ, exclusion) répond 400, code `40166` ; après une simple coupure, la place d’avant garde son billet, et il suffit de redemander le salon.
- **Le serveur garde 1 000 billets au plus**, un seul par personne ; au-delà, le plus ancien est oublié et son appareil reçoit 409, code `40159`.
- **Les places survivent à un redémarrage.** La table `voice_places` garde, pour chaque personne assise ou munie d’un billet de moins de 5 minutes, une ligne : le compte, l’appareil, le salon ou l’appel, et si l’appel avait été décroché ; aucune heure, aucun historique. Une fin **efface** la ligne avant la réponse de la route (5 secondes au plus) ; une arrivée ou un déplacement l’écrit dans la seconde, sans faire attendre personne. Au démarrage, la table est lue avant le premier retour accepté : chaque ligne devient un billet, valable 5 minutes, pour ce seul appareil et ce seul lieu. Tant qu’elle ne se lit pas, tout retour reçoit 503, code `50005`, et une entrée voulue passe. Supprimer le compte, la session, le salon ou la conversation efface la ligne. Une écriture ratée est journalisée puis retentée toutes les 30 secondes, et ne fait pas échouer l’exclusion.
- **Limites après un redémarrage.** Si la base n’a pas pu effacer une ligne avant l’arrêt, malgré un dernier essai quand le serveur s’arrête proprement, l’appareil inscrit peut revenir seul dans les 5 minutes, avec ses droits relus. Une place prise moins d’une seconde avant un arrêt brutal n’est pas écrite : la personne rentre d’un clic. Une fin qui ne passe par aucune route (opcode 4 du gateway, droit perdu, appel qui expire) est effacée dans la seconde qui suit.
- **Pourquoi 5 minutes** (`RESTART_GRACE`). Le client attend au plus 15 secondes entre deux essais de reconnexion du gateway, 60 secondes quand la personne a trop de sessions ouvertes, puis refait son retour toutes les 20 à 30 secondes quand la réponse est 503, 429 ou une erreur de réseau : 5 minutes laissent plusieurs essais à chacun. Passé ce délai, un appareil reçoit 409, code `40159`.
- **Un salon créé à la demande attend son dernier occupant.** Vidé par une coupure, il est gardé 60 secondes, puis supprimé au passage suivant de l’horloge (toutes les 15 secondes) ; vidé par un départ voulu, il disparaît aussitôt.
- **Une entrée voulue passe avant un retour.** Si la personne choisit un autre salon pendant que son appareil revient, c’est ce salon qu’elle obtient, quel que soit l’ordre des lectures. Une fin décidée pendant que les droits d’un retour sont lus l’emporte de la même façon.
- **Un retour ne sonne pas ceux qui sont partis.** Une personne qui attendait seule dans un appel déjà décroché le retrouve après une coupure sans que `CALL_RINGING` reparte : seuls sonnent ceux que la coupure a sortis eux aussi. Un appel que personne n’avait décroché sonne de nouveau.
- **La décision est relue avant d’asseoir.** Elle est prise une première fois à la demande, puis une seconde fois au moment d’asseoir la personne, sous le verrou du registre (`VoiceRegistry::ask_back`, `settle`) : un retour dont le billet a disparu entre les deux n’assoit personne. Sans `returning`, la demande est celle d’une personne qui choisit d’entrer : seuls ses droits comptent. Déconnecter un membre d’un salon ne lui interdit donc pas d’y rentrer lui-même ; pour cela, retirez-lui `CONNECT` ou excluez-le temporairement. Les robots ne sont pas concernés.
- **Une révocation d’appareil n’attend pas la base.** Les routes qui révoquent une session le disent aussi en mémoire : la place, le relais WebSocket et la connexion gateway de l’appareil se ferment aussitôt.
- **Des connexions sont réservées à ces lectures** (`Db::rights`, quatre, en lecture seule) : le reste du serveur, même saturé, ne peut pas rendre les droits illisibles. Deux servent aux portes, deux aux relectures.
- **Toute fin passe par `voice_state::end_occupation`**, qui ferme la session SFU et les connexions au relais WebSocket du compte dans les salons où il n’est plus assis. La révocation d’une connexion ferme ses propres chemins, même quand elle ne tient pas le siège ; un appareil sans siège mais non révoqué garde son repli.
- **Seul l’appareil assis change ou quitte sa place.** Un autre appareil du même compte reçoit 400 pour `POST /voice/leave` et pour `PATCH /voice/state`, et son opcode 4 est ignoré : il ne peut ni couper le micro, ni raccrocher, ni accorder un enregistrement à la place du premier. Une seule exception : retirer un accord (`allow_voice_replay` ou `allow_stream_clips` à `false`) est toujours accepté, depuis n’importe quel appareil. Pour reprendre le vocal, l’autre appareil fait une entrée ordinaire.
- **Dans un même navigateur, un seul onglet tient le vocal.** Les onglets partagent la même session, donc le serveur ne les distingue pas : l’onglet qui entre le dernier le dit aux autres (`BroadcastChannel`), qui ferment le micro, l’image et leur lien, et affichent « Vocal repris dans un autre onglet ». Un navigateur sans `BroadcastChannel` garde l’ancien comportement.
- **Un appareil qui n’entend plus rien coupe son micro.** Quand ni le lien vocal ni le gateway n’ont répondu depuis 46 secondes, le client ferme le micro et l’image de lui-même, l’affiche comme une suspension et revient seul dès que le serveur répond.
- **Une place prise par un autre appareil du même compte est annoncée comme un départ, puis comme une arrivée**, même dans le même salon : `VOICE_STATE_UPDATE` avec `channel_id: null`, puis avec le salon. Les autres clients ferment ainsi la liaison pair-à-pair de l’ancien appareil et appellent le nouveau. L’appareil qui vient de s’asseoir ne reçoit pas le départ de l’occupation précédente.
- **Ce qui a échappé est rattrapé.** Toutes les 30 secondes, `sweep_orphans` relit tous les droits de chaque place, robots compris, la moins récemment lue d’abord ; il ferme ou réduit ce qui n’est plus permis. Au même rythme, `gateway/relay_census.rs` compare la liste `SESSIONS` aux occupations et ferme, par sa clé exacte, une session que personne ne tient depuis 25 secondes au moins, donc au second passage. Le premier passage a lieu au démarrage du serveur. Un client qui revient ouvre une nouvelle session : la fermeture de l’ancienne ne le touche pas.

Un SFU appartient à un seul `rcord-server`. Un SFU d’une version antérieure, qui ne connaît pas `SESSIONS`, est comparé par personne et par salon à l’aide de `STATUS`, ce qui est moins précis ; le serveur l’écrit une fois dans son journal (`the SFU is older than this server`) : mettez les deux programmes à jour ensemble. En pair-à-pair, le serveur ne porte pas le média : il cesse de transmettre les signaux, et ce sont les autres clients qui ferment la liaison à l’annonce du départ.

## Jeton vocal

`/voice/join` exige un salon vocal de la guilde indiquée, l’appartenance à cette guilde et la permission `CONNECT`. Tant que `RCORD_VOICE_TOKEN_SECRET` est vide, `endpoint` et `token` valent `null` et le mode est `p2p`.

Le jeton est une chaîne de 138 caractères hexadécimaux minuscules :

| Octets | Contenu |
| --- | --- |
| 1 | version `01` |
| 8 + 8 + 8 | `user_id`, `guild_id` (0 pour un appel privé), `channel_id` (identifiant du message privé pour un appel privé) (u64 big-endian) |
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
2. Chaque client ouvre une `RTCPeerConnection` par autre participant. Dans chaque paire, seul le membre d’identifiant le plus petit envoie l’offre, par le gateway (opcode 12, `Voice Signal`) : à son arrivée, ou quand un membre d’identifiant plus grand entre dans le salon ; il rappelle au bout de 6 secondes sans connexion, cinq fois au plus. Le destinataire répond, puis les deux côtés échangent leurs candidats ICE par le même opcode. Le serveur ne relaie un signal qu’entre deux membres inscrits dans le même salon vocal, et seulement depuis l’appareil qui tient la place de l’émetteur. Format et limites : `gateway.md`, section « Voix ».
3. Mute et sourdine : opcode 4.
4. Le serveur retire l’état vocal quand la dernière connexion gateway de l’utilisateur se ferme. Le client web refait de lui-même `POST /voice/join`, avec `returning: true`, dès que son gateway est rétabli.

`RCORD_STUN_SERVERS` : au plus quatre URL `stun:` ou `stuns:` séparées par des virgules, vide par défaut. Sans serveur STUN, seuls des clients du même réseau local se joignent directement. Depuis J48, un relais TURN facultatif peut s’ajouter (section « Relais TURN ») ; quand aucun chemin WebRTC ne s’établit, le repli par WebSocket ci-dessous prend le relais.

Le maillage ouvre une connexion par paire de participants et convient aux salons de deux ou trois personnes. `server_mute` et `server_deaf` n’y sont appliqués que par les clients : celui qui est visé coupe son micro ou son écoute, les autres coupent sa piste.

## Repli par WebSocket (relais média de `rcord-server`)

Quand WebRTC ne passe pas (UDP du SFU injoignable derrière un tunnel HTTP, un pare-feu ou un réseau d’entreprise ; pair-à-pair sans chemin direct), la voix et la vidéo passent par un WebSocket ouvert sur le port et l’origine de l’API : `GET /api/v1/voice/relay`. Tout ce qui laisse passer l’API le laisse passer. Le relais ne remplace pas WebRTC : il ne transporte que les flux qui n’ont pas d’autre chemin. Types et constantes : `crates/rcord-proto/src/relay.rs` ; salle et routage : `crates/rcord-server/src/gateway/relay.rs`.

**Ouverture.** Le relais suit les règles d’ouverture du gateway (J15) : `wss://` dérivé de l’adresse HTTPS de l’API (`ws://` seulement pour `localhost` et `127.0.0.1`), 403 pour une requête en clair venue d’une autre machine et pour un en-tête `Origin` étranger. Après un `POST /voice/join` réussi, le client ouvre le WebSocket et envoie sous 5 secondes `{ "op": "hello", "token": "<jeton de session>", "webrtc"?: bool, "unreachable"?: [ids] }` ; les deux champs facultatifs donnent d’emblée l’état décrit plus bas pour `status` (une reconnexion ne repasse donc pas par un état « tout va bien »). Le serveur répond `{ "op": "ready", "user_id", "channel_id", "audio_max_bytes": 1500, "video_max_bytes": 524288 }`, ou `{ "op": "error", "message": "unauthorized" | "not in a voice channel" | "another device holds this voice seat" }` puis ferme. Une seconde connexion du même appareil remplace la première ; depuis R2, un appareil du même compte qui ne tient pas la place est refusé et ne prend plus le relais de celui qui la tient. Le serveur relit les droits une fois la connexion inscrite (`{ "op": "error", "message": "forbidden" }` sinon), la ferme dès que l’utilisateur quitte ou change de salon vocal ou que la session qui l’a ouverte est révoquée (une vérification toutes les 500 ms reste en secours) et envoie un ping toutes les 15 secondes.

**Messages du client (texte JSON).**

- `{ "op": "status", "webrtc": bool, "unreachable": [ids] }` : `webrtc` dit si le chemin WebRTC du client marche (mode `sfu` : connexion au SFU établie) ; `unreachable` liste les participants qu’il ne joint pas en pair-à-pair (64 au plus). À l’ouverture, `webrtc` vaut `true` et la liste est vide.
- `{ "op": "watch", "streams": [{ "user_id", "source": "screen" | "camera" }] }` : ensemble complet des flux vidéo voulus par le relais (8 au plus) ; il remplace le précédent.
- `{ "op": "keyframe", "user_id", "source" }` : demande d’image clé pour un flux regardé.

**Messages du serveur (texte JSON).**

- `{ "op": "peers", "present": [ids], "relay_only": [ids] }` : membres du salon connectés au relais et, parmi eux, ceux dont `webrtc` vaut `false` ; envoyé à chaque changement.
- `{ "op": "demand", "audio": bool, "screen": bool, "camera": bool, "keyframe"?: ["screen" | "camera"] }` : ce que le client doit émettre par le relais. `audio` est vrai dès qu’au moins un autre participant n’a pas de chemin WebRTC avec lui ; `screen` et `camera` sont vrais quand le client publie cette source et qu’un spectateur l’a demandée ; `keyframe` liste les sources dont la prochaine image doit être une image clé (au plus une demande par seconde et par source).

**Trames binaires.** Montantes : `[kind u8][flags u8][timestamp_us u64 gros-boutiste][charge]` (10 octets d’en-tête). Descendantes : `[kind][flags][sender u64][timestamp_us u64][charge]` (18 octets). `kind` : 1 audio (un paquet Opus de 20 ms), 2 écran, 3 caméra (un bloc VP8 encodé). `flags`, bit 0 : image clé.

**Routage.**

- Audio de S vers R : seulement si `!S.webrtc`, ou `!R.webrtc`, ou si l’un a listé l’autre dans `unreachable`. Jamais si S est rendu muet par un modérateur (lu à chaque trame), jamais vers un R en sourdine (lu à chaque trame aussi). Le muet volontaire est appliqué par le client, qui cesse d’émettre.
- Vidéo de S vers R : seulement si R a listé le flux dans `watch` et si S a son drapeau `self_stream` (écran) ou `self_video` (caméra), donc la permission `STREAM`. Un spectateur ne reçoit rien avant une image clé ; si sa file d’envoi (256 messages) déborde, il est remis en attente d’image clé et le serveur en demande une à l’émetteur.

**Limites.** Charge audio de 1 500 octets au plus, vidéo de 524 288 octets au plus, 1 536 Kio par seconde et par connexion (au-delà, les trames sont ignorées) ; autant de connexions que `RCORD_MAX_WS_CONNECTIONS`, compté à part du gateway. Les trames mal formées sont ignorées.

**Sécurité.** Dans un appel « Non chiffré », le relais lit les médias en clair, comme le SFU (chiffrement de saut en saut : TLS entre le navigateur et le serveur quand l’instance est servie en HTTPS). Dans un appel « Chiffré (expérimental) » (J62c), la charge de chaque trame binaire est chiffrée par l’appareil qui l’envoie : le relais jette toute trame sans marqueur, compte chaque paquet de voix pour 20 ms et ne lit que l’en-tête et le marqueur (`voice-e2ee.md`, section 14). Le jeton de session ne circule que dans le premier message, jamais dans l’URL.

**Côté interface.** Le client annonce `webrtc: false` quand sa connexion au SFU n’est pas établie 4 secondes après l’entrée dans le salon (ou échoue), reste dans le salon et bascule sur le relais ; en pair-à-pair, il liste les participants qu’il ne joint pas. Audio en Opus et vidéo en VP8 par WebCodecs : un navigateur sans WebCodecs garde le comportement d’avant.

### Garde-fous du relais (J47d)

- `Hello` attendu dans les 3 s ; la socket attend d’abord dans une salle d’attente par réseau, puis prend une place de relais (ou de voix de robot, qui a sa propre réserve) seulement après un `Hello` valide.
- Messages de contrôle : 40 par 10 s (file de 32), fermeture au-delà. Audio et son d’écran : paquets Opus valides seulement, 100 paquets par seconde et 1,25 s d’audio par seconde (2 s d’avance).
- La session gateway est revérifiée toutes les 30 s ; un membre réduit au silence (`server_mute` ou `suppress`) ne publie plus ni voix ni son d’écran, et ses pairs en sont avertis.
- Un compte ne tient pas plus de 4 robots assis en vocal en même temps (`40088`) ; un robot assis depuis 60 s sans WebSocket `/voice/bot` vivante est libéré.

## Modération vocale

`PATCH /api/v1/guilds/{guild_id}/voice-states/{user_id}` (voir `rest-api.md`) rend muet, met en sourdine, déplace ou déconnecte un participant. `server_mute` et `server_deaf` sont enregistrés sur le membre (migration `0010`) et s’appliquent de nouveau à chaque arrivée dans un salon vocal de la guilde, jusqu’à ce qu’un modérateur les lève. Le serveur prévient aussitôt le SFU : `STATE` pour mute et sourdine, `DISCONNECT` pour un déplacement ou une déconnexion.

Un membre qui perd `VIEW_CHANNEL` ou `CONNECT` dans le salon où il se trouve (réglage de salon, rôle modifié, supprimé, attribué ou retiré, transfert de propriété) en est retiré automatiquement : `VOICE_STATE_UPDATE` avec `channel_id: null` et fermeture de sa session SFU.

## Sécurité

- Tout le média est chiffré par DTLS-SRTP entre chaque navigateur et le SFU. Le chiffrement est de saut en saut : le SFU déchiffre et rechiffre chaque trame, il pourrait donc l’écouter.
- Le canal de contrôle est authentifié et lié requête par requête, mais pas chiffré : les SDP qu’il porte contiennent les identifiants ICE et l’empreinte DTLS. Il doit rester sur l’interface de bouclage ou un réseau privé.
- L’ouverture d’une session exige le jeton à usage unique ; la renégociation et les abonnements exigent la clé de session, transmise au client par HTTPS (Caddy) et jamais sur le port UDP.
- Une requête STUN n’est acceptée que si son `ufrag` et son intégrité correspondent à la session ; un paquet DTLS ou SRTP n’est accepté que depuis l’adresse validée par ICE.
- `server_mute` et `server_deaf` sont imposés par le SFU en mode `sfu`, seulement par les clients en mode `p2p`. Depuis J47d, `suppress` (pas de `SPEAK`) est imposé de la même façon, et le drapeau `silenced` du SFU coupe aussi la publication du son d’écran ; les sanctions survivent à un départ de la guilde.

## Appels privés (J10)

Un message privé, 1 à 1 ou de groupe, accueille un appel vocal et vidéo exactement comme un salon vocal de serveur : son identifiant `dm_id` tient lieu de `channel_id` dans le registre vocal, au SFU (salle, jeton, `OFFER`, `STATE`, `DISCONNECT`) et dans le relais WebSocket. Les trois chemins média (SFU, pair-à-pair, relais WebSocket) fonctionnent sans changement côté `rcord-voice` : le jeton d’un appel privé porte `guild_id = 0` et `channel_id = dm_id`.

**Entrer.** `POST /api/v1/voice/join` avec `{ "dm_id" }` (sans `guild_id` ni `channel_id` ; un corps qui nomme les deux cibles, ou aucune, répond 400). Le serveur vérifie que l’utilisateur est destinataire (404 sinon) et, pour un message privé 1 à 1, qu’aucun des deux n’a bloqué l’autre (403), avant puis après son inscription. La réponse porte `guild_id: null`, `channel_id` et `dm_id` égaux à l’identifiant du message privé. Le même contrôle (destinataire, blocage) est refait par `PATCH /voice/state`, `POST /voice/sfu`, l’opcode 4 et l’ouverture du relais WebSocket (`{ "op": "error", "message": "forbidden" }`). Dans un message privé, tout destinataire a d’office le droit `STREAM` : écran et caméra sont permis sans permission de guilde.

**Diffusion.** `VOICE_STATE_UPDATE`, `VOICE_MODE_UPDATE`, `VOICE_SIGNAL` et `VOICE_SPEAKING` d’un appel privé portent `guild_id: null` et `dm_id`, et ne partent qu’aux destinataires du message privé (et non à une guilde). `READY.voice_states` inclut les participants des appels des messages privés de l’utilisateur ; `READY.calls` liste ces appels.

**Sonnerie.** Le premier participant qui entre ouvre l’appel : il en devient l’appelant, et tous les autres destinataires (sauf ceux qui ont un blocage avec lui) entrent dans la liste `ringing` ; les destinataires reçoivent `CALL_RINGING`. Chaque arrivée retire l’arrivant de `ringing` ; tout changement (arrivée, départ, drapeaux `self_mute`, `self_deaf`, `self_stream`, `self_video`, refus, fin de sonnerie) envoie `CALL_UPDATE` avec l’état complet. `POST /dms/{dm_id}/call/ring` refait sonner les destinataires absents (le demandeur doit être dans l’appel, sinon 400). `POST /dms/{dm_id}/call/decline` retire le demandeur de `ringing`, sans couper l’appel des autres.

**Fin.** `CALL_ENDED { dm_id, reason }` part aux destinataires quand :

| `reason` | Cause |
| --- | --- |
| `left` | le dernier participant est parti |
| `unanswered` | 45 secondes après la sonnerie, personne n’a répondu et l’appelant est seul : il est retiré de l’appel |
| `declined` | tous les destinataires sonnés ont refusé alors que l’appelant est seul : il est retiré de l’appel |
| `blocked` | l’un des deux destinataires d’un message privé 1 à 1 a bloqué l’autre : les participants sont retirés |

Quand l’appel a eu une réponse, la fin du délai de 45 secondes ne fait qu’arrêter la sonnerie des destinataires restés silencieux (`CALL_UPDATE` avec `ringing: []`). Un nouvel appel (`ring`) relance le délai. Les états d’appel ne vivent qu’en mémoire : un redémarrage du serveur les efface. Seul reste, dans `voice_places`, le fait qu’un appel avait été décroché, pour ne pas refaire sonner tout le monde quand quelqu’un y revient.

## Partage à 60 i/s, son de l’écran, détection de la voix, sonde et soundboard (J11)

### Profils de qualité

`StreamQuality` compte six valeurs : `auto`, `720p30`, `1080p30`, `720p60`, `1080p60`, `1440p60` (douze depuis J61a, voir plus bas). Ces profils sont ouverts à tout membre qui a `STREAM` (et d’office dans un appel privé) ; aucune permission nouvelle.

| Profil d’émission | Couche `low` | Couche `mid` | Couche `high` |
| --- | --- | --- | --- |
| `720p30` | ÷2, 300 kbit/s, 30 i/s | 720p, 2,5 Mbit/s, 30 i/s | inactive |
| `1080p30` | ÷3, 300 kbit/s, 30 i/s | ÷1,5, 2,5 Mbit/s, 30 i/s | 1080p, 6 Mbit/s, 30 i/s |
| `720p60` | ÷2, 500 kbit/s, 30 i/s | 720p, 4 Mbit/s, 60 i/s | inactive |
| `1080p60` | ÷3, 500 kbit/s, 30 i/s | ÷1,5, 3 Mbit/s, 60 i/s | 1080p, 8 Mbit/s, 60 i/s |
| `1440p60` | ÷4, 500 kbit/s, 30 i/s | ÷2, 3 Mbit/s, 60 i/s | 1440p, 12 Mbit/s, 60 i/s |
| `1440p30` (J61a) | ÷4, 400 kbit/s, 30 i/s | ÷2, 2,5 Mbit/s, 30 i/s | 1440p, 8 Mbit/s, 30 i/s |
| `2160p30` (J61a) | ÷6, 600 kbit/s, 30 i/s | ÷3, 3 Mbit/s, 30 i/s | 2160p, 14 Mbit/s, 30 i/s |
| `2160p60` (J61a) | ÷6, 800 kbit/s, 30 i/s | ÷3, 4,5 Mbit/s, 60 i/s | 2160p, 20 Mbit/s, 60 i/s |

L’émetteur déclare son profil dans `publications` (`{ "mid", "source", "profile"? }`) ; un changement de profil en cours de partage renégocie pour le transmettre. Le SFU en tire, pour chaque publication, les débits des couches et les seuils de la qualité automatique (`LayerPlan` de `simulcast.rs`) : 1 200 et 4 000 kbit/s pour `1080p30` et sans profil (comportement d’avant J11), 2 000 et 6 000 pour `720p60`, 1 500 et 5 400 pour `1080p60`, 1 500 et 8 000 pour `1440p60`. Côté spectateur, `quality` plafonne la couche : `720p30` et `720p60` donnent `mid`, `1080p30`, `1080p60` et `1440p60` donnent `high` (dans la limite des couches émises) ; l’interface propose « Auto », « 720p » et « Pleine qualité ». Le débit visé par l’estimation de bande passante d’un spectateur suit la couche plafond du profil regardé (12 Mbit/s au plus en `auto` sur un `1440p60`).

### Qualité automatique stable

Depuis J61a, cette règle n’est plus que la première sélection : voir « Simulcast adaptatif par spectateur (J61a) ». `simulcast::select_layer(estimation, couche courante, plan)` applique une hystérésis de 15 % : monter d’une couche demande 115 % du seuil, la garder 85 %. `LayerSelector`, tenu par chaque abonnement vidéo, n’adopte une couche différente qu’après 3 secondes de proposition continue (dans les deux sens) ; la première sélection, un changement de `quality` ou de flux, et la disparition de la couche courante (choix borné par les couches réellement reçues) s’appliquent tout de suite. Quand l’émetteur suivi change de session SFU, l’abonnement repart sur une image clé.

### Son de l’écran

`getDisplayMedia` est demandé avec `audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false }`. Si le navigateur fournit une piste audio (onglet, fenêtre ou écran selon le système), elle part en Opus stéréo à 96 kbit/s :

- par le SFU, sur un transceiver audio `sendonly` déclaré `{ "mid", "source": "screen", "track": "audio" }` (`SFU_PUBLICATIONS_MAX` passe à 3 : écran, son de l’écran, caméra ; 400 pour une piste audio d’une autre source que l’écran ou un couple source et piste déclaré deux fois). Le spectateur s’abonne par `{ "mid", "user_id", "source": "screen", "track": "audio" }` sur un transceiver audio `recvonly`. Le SFU ne relaie ce son qu’aux spectateurs qui ont à la fois l’abonnement audio et l’abonnement vidéo à l’écran de l’émetteur, jamais à un spectateur en sourdine, et seulement si l’émetteur a `self_stream` ; le micro coupé de l’émetteur ne coupe pas ce son. Le client ajoute `stereo=1;sprop-stereo=1;maxaveragebitrate=96000` au `fmtp` Opus de la réponse pour ce seul `mid`, et `stereo=1` aux sections audio de sa propre offre pour décoder en stéréo (retour à l’offre d’origine si le navigateur refuse la retouche) ;
- par le relais WebSocket, en trames de type 4 (`RelayKind::ScreenAudio`, 1 500 octets au plus) envoyées tant que `demand.screen` est vrai, routées vers les membres qui regardent l’écran de l’émetteur (`watch`), sans attente d’image clé, jamais vers un membre en sourdine.

Chaque tuile d’écran porte un curseur de volume propre (0 à 100 %), gardé par spectateur et par émetteur (`rcord.streamVolumes`).

### Micro-coupure de l’émetteur

Une coupure du gateway de l’émetteur le retire du salon (départ, retour sans diffusion, puis diffusion). Le spectateur garde alors son abonnement 10 secondes (`STREAM_HOLD_MS`, `lib/streamHold.ts`) : la tuile affiche « le flux reprend tout seul », l’abonnement SFU et la demande du relais restent en place, et le flux reprend sans nouveau clic dès que l’émetteur rediffuse. Un arrêt explicite du partage (diffusion qui s’arrête sans départ) coupe aussitôt. Côté relais, le départ d’un émetteur ne retire plus les demandes `watch` de ses spectateurs : elles attendent une image clé, réclamée dès son retour.

### Détection de la voix

En mode détection de la voix (`ptt_enabled` faux), un worklet (`voice-gate-worklet.js`) mesure le niveau RMS du micro par fenêtres de 20 ms ; la piste réellement émise (une copie de la piste du micro, ou la sortie du mélangeur du soundboard) n’est active (`track.enabled`) que pendant la parole, avec un maintien de 180 ms sous `vad_threshold`. Piste désactivée : WebRTC n’envoie plus que des trames de silence et le relais n’encode ni n’envoie plus rien. Faute de mesure récente (contexte audio suspendu, worklet indisponible), la porte reste ouverte. Elle est forcée ouverte pendant un son du soundboard.

### Sonde UDP

Quand un client en mode `sfu` passe par le relais WebSocket, `RelaySession` lance toutes les 45 secondes une sonde : `POST /voice/token` fournit un jeton vocal neuf, un second lien WebRTC (micro, publications en cours, abonnements) négocie avec le SFU sans jouer de son ; s’il atteint l’état `connected` en 8 secondes, il remplace le lien vocal, le client se déclare joignable au relais (qui cesse de relayer son audio) et les visionnages repassent par le SFU. Sinon le lien d’essai est fermé et le relais continue sans coupure.

### Soundboard

Un son se joue depuis le dock : le client prévient le serveur (`POST /voice/soundboard`), qui vérifie l’appel, le micro (403 si muet ou en sourdine) et le son, puis diffuse `VOICE_SOUNDBOARD` à l’audience vocale (badge animé sur l’avatar) ; le son est mélangé dans la piste émise (WebRTC et relais), joué localement et borné à 5 secondes. Les six sons intégrés (`airhorn`, `applause`, `drumroll`, `chime`, `tada`, `sad-trombone`) sont synthétisés par le client ; dans un appel privé seuls eux sont jouables. Sons des serveurs : `rest-api.md`, « Soundboard ».

## Capture native de l’application de bureau (J21)

Dans `rcord.exe` (feature `desktop-gui`, Windows seulement), « Partager l’écran » ne passe plus par `getDisplayMedia` : l’interface ouvre sa propre fenêtre de sélection et la capture est faite par le processus de bureau, sans aucune injection dans un autre processus. Rien ne change pour le serveur ni pour le SFU : la piste obtenue est publiée exactement comme une piste de `getDisplayMedia` (profil `ShareProfile`, son de l’écran en piste `audio`).

Commandes Tauri (code dans `apps/desktop/src-tauri/src/desktop/capture.rs`) :

| Commande | Arguments | Réponse |
| --- | --- | --- |
| `list_capture_sources` | aucun | `{ screens: [{ id, name, width, height, primary, thumbnail_data_url }], windows: [{ id, title, app_name, width, height, minimized, thumbnail_data_url }] }` |
| `start_native_capture` | `sourceKind` (`screen` ou `window`), `sourceId`, `width`, `height`, `fps` (1 à 60), `captureAudio` | `{ port, token, path, source_kind, source_id, width, height, fps, audio, isolated }`, `isolated` disant si la source est sans lien prouvé avec l’appel (« Clips vidéo d’un partage »), `audio` valant `null` ou `{ sample_rate, channels, mode }` |
| `configure_native_capture` | `width`, `height`, `fps` | `true` si une capture tourne |
| `stop_native_capture` | aucun | `true` si une capture a été arrêtée |

- Écrans : `id` est le nom du périphérique (`\\.\DISPLAY1`), `name` vaut « Écran N (L×H) », l’écran principal en premier. Fenêtres : `id` est le `HWND` en décimal ; sont écartées les fenêtres invisibles, masquées par DWM (`DWMWA_CLOAKED`), sans titre, de taille nulle, outils, possédées ou non activables (sauf `WS_EX_APPWINDOW`), celles du bureau et de la barre des tâches, et toutes celles du processus de rcord. Vignettes JPEG d’au plus 320×180 en URL `data:` ; une fenêtre réduite ou qui ne répond plus est représentée par son icône.
- Vidéo : GDI cadencé (`BitBlt` ou `StretchBlt` en `HALFTONE` depuis l’écran, `PrintWindow` avec `PW_RENDERFULLCONTENT` pour une fenêtre, découpée à `DWMWA_EXTENDED_FRAME_BOUNDS`), curseur dessiné, image réduite pour tenir dans `width`×`height` sans jamais l’agrandir, côtés pairs.
- Son : WASAPI en bouclage à 48 kHz stéréo. Fenêtre : capture par processus (arbre du processus de la fenêtre, Windows 10 build 20348 et suivants), `mode` = `application`, seulement si ce programme n’a aucun lien connu avec rcord : s’il l’a lancé, directement ou non, s’il a été lancé par lui, ou si la liste des programmes ne se lit pas, la fenêtre est partagée sans son (`inseparable`). Écran : tout le son du système sauf le processus principal de WebView2 (`BrowserProcessId`) et ceux qu’il a lancés, car c’est lui qui joue l’appel, pas `rcord.exe` ; `mode` = `system_without_rcord`. Si ce processus reste inconnu, ou si Windows refuse la capture par processus, le partage part sans son et `audio_issue` le dit (`inseparable`, `unsupported`, `refused`, `busy`, `timeout`, `failed`) : rcord ne capture jamais le mélange complet, qui contiendrait l’appel. Les fenêtres des programmes lancés par rcord, moteur WebView2 compris, ne sont pas proposées dans le sélecteur. Une fenêtre dont l’identifiant passe à un autre programme met fin à la capture.
- Transport vers la page : WebSocket sur `127.0.0.1`, port éphémère, chemin `path` (`/capture`) et paramètre `token` (256 bits aléatoires de `BCryptGenRandom`, comparés en temps constant). Une seule connexion admise : le port se ferme dès la première poignée de main valide ; 403 sinon, et la capture s’arrête après 16 refus ou 20 s sans client. Messages binaires du serveur seulement, en-tête de 16 octets, entiers en petit-boutiste :
  - octet 0 = 1 (vidéo), octet 1 = 1 (I420), largeur et hauteur en `u16` aux octets 2 et 4, horodatage en microsecondes en `u64` à l’octet 8, puis les plans Y, U et V (BT.709, plage limitée) ;
  - octet 0 = 2 (son), octet 1 = nombre de canaux (2), fréquence en `u32` à l’octet 4, horodatage en `u64` à l’octet 8, puis les échantillons `f32` entrelacés.
- Une seule image en attente (la plus récente remplace celle qui n’est pas partie) et au plus 48 paquets de son en file : rien ne s’accumule si la page ne suit pas. Un ping toutes les 500 ms sans image ; écriture limitée à 3 s.
- Arrêt : `stop_native_capture`, la fermeture de la fenêtre de l’application (qui passe dans la zone de notification ; l’appel continue), la fermeture du socket par la page, la disparition de la fenêtre capturée ou une erreur d’écriture arrêtent tous les fils (vidéo, son, socket) et ferment le port ; `start_native_capture` arrête d’abord une capture en cours.
- Partage fait dans un navigateur : la page demande `restrictOwnAudio`, qui retire de la capture le son joué par rcord, donc l’appel. Le son d’une fenêtre ou d’un écran n’est proposé que si le navigateur connaît cette contrainte, et n’est gardé que si la piste reçue la déclare appliquée ; sinon elle est arrêtée et le partage continue sans son (`inseparable`). Le son d’un onglet est gardé sans cette vérification : c’est celui du seul onglet choisi, et l’onglet qui partage, celui qui joue l’appel, n’est pas proposé (`selfBrowserSurface`). Un autre onglet de rcord peut l’être ; s’il est lui-même dans un vocal, son appel fait partie de ce qui est partagé. Si la source d’un partage devient une fenêtre ou un écran en route, la règle s’applique de nouveau. Chrome applique la contrainte sous Windows 11 et macOS 14.2 et suivants ; mesuré avec Chrome 159 sous Windows 11.
- Côté page (`apps/desktop/ui/src/lib/desktopCapture.ts`, chargé à la demande) : `MediaStreamTrackGenerator` et `VideoFrame` (repli sur `<canvas>.captureStream`), `AudioWorklet` vers `MediaStreamAudioDestinationNode` avec un retard plafonné à 200 ms. La CSP de la fenêtre admet déjà `ws://127.0.0.1:*`.

## Chuchotement ciblé (J24)

Un participant peut ne parler qu’à certains membres de son salon vocal ou de son appel privé, à la manière de TeamSpeak. L’état est tenu par le serveur, appliqué par le SFU et par le relais, et respecté par le client en pair-à-pair.

- **Demande** : `PATCH /api/v1/voice/state` avec `{ "whisper_targets": ["<user_id>", …] }`, ou l’opcode 4 avec le même champ facultatif. Absent : rien ne change ; liste vide : retour à la parole vers tout le salon. Le serveur trie et dédoublonne la liste, refuse (400) soi-même, plus de 10 cibles (`WHISPER_TARGETS_MAX`) et toute cible absente du salon de l’émetteur ; sur l’opcode 4, un refus est ignoré.
- **Registre** (`gateway/voice_state.rs`) : la liste vit à côté de l’état vocal (`VoiceRegistry::set_whisper`, `whisper_of`, `with_whisper`, `whispers_towards`). Elle s’efface quand l’émetteur rejoint de nouveau un salon (même le sien), est déplacé, quitte le salon ou en est exclu, ou quand l’appel se termine ; chaque effacement est annoncé (`settle_whispers`). Une cible qui part reste dans la liste : l’émetteur ne parle alors à personne d’autre, jamais à tout le salon ; revenue, elle l’entend de nouveau et reçoit l’indicateur (`greet_whispers`).
- **SFU** : `STATE` et `OFFER` du canal de contrôle portent `whisper_targets` (absent du JSON quand la liste est vide). `MediaFlags.whisper_targets` restreint la route audio de l’émetteur (`Engine::recompute`) aux seules cibles présentes, sourdine comprise ; vidéo et son de l’écran ne changent pas. Le serveur attend la réponse du SFU (`request`) avant de répondre 200 : quand la route HTTP répond, la route du SFU est déjà resserrée ; si le SFU ne répond pas (injoignable, délai de 5 s, refus), la liste précédente est rétablie, rien n’est annoncé et `PATCH /voice/state` répond 503 (l’opcode 4 ignore l’échec) ; un retour à la parole vers tous n’est jamais refusé ; chaque `STATE` envoyé ensuite (micro, sourdine, vidéo) et chaque renégociation portent la liste courante.
- **Relais** (`gateway/relay.rs`) : la liste est relue dans le registre à chaque trame (`with_whisper`) ; `RelayHub::route` ne transmet le micro qu’aux cibles, et la demande `audio` envoyée à l’émetteur ne compte que les cibles qui ont besoin du relais.
- **Pair-à-pair** : le client remplace par `null` la piste de micro des connexions vers les pairs hors cible (`setWhisperTargets`, `whisperReaches`), y compris pour un pair qui arrive ou après un changement de micro.
- **Indicateur** : `VOICE_WHISPER_UPDATE` (voir `gateway.md`) ne part qu’à l’émetteur (liste complète) et à chaque cible (`targets: [elle-même]`) ; une cible retirée reçoit `targets: []`. Pendant un chuchotement, `VOICE_SPEAKING` de l’émetteur ne part qu’à ses cibles présentes dans le salon ; au début et à chaque changement, un `VOICE_SPEAKING` `speaking: false` part vers tout le salon pour éteindre un anneau resté allumé.

## Mini-overlay vocal de l’application de bureau (J24)

Fenêtre Tauri séparée `voice-overlay` (déclarée dans `tauri.conf.json` avec `create: false`, page `overlay.html` du paquet de l’interface), sans aucune injection dans un jeu (ni DirectX ni Vulkan) : `decorations: false`, `transparent: true`, `alwaysOnTop: true`, `skipTaskbar: true`, `resizable: false`, `focus: false`, `shadow: false`. Verrouillée, elle porte `WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE` (les clics la traversent, elle ne prend jamais le premier plan) ; déverrouillée, ces trois bits sont retirés pour la déplacer (zone `data-tauri-drag-region`). Toujours `WS_EX_TOOLWINDOW` (hors d’Alt+Tab) et affichée par `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE | SWP_SHOWWINDOW)`. Code dans `apps/desktop/src-tauri/src/desktop/overlay.rs`.

| Commande | Arguments | Réponse |
| --- | --- | --- |
| `overlay_settings` | aucun | `{ enabled, locked, position }` |
| `set_overlay_enabled` | `enabled` | réglages enregistrés |
| `set_overlay_locked` | `locked` | réglages enregistrés |
| `update_overlay_state` | `participants: [{ id, name, avatar, speaking, muted, deafened, whispering }]` | rien |
| `overlay_snapshot` | aucun (appelée par la page de l’overlay) | `{ locked, participants }` |

- Réglages dans `%APPDATA%pp.rcord.desktopoice-overlay.json` (désactivé et verrouillé par défaut, fichier illisible ⇒ défauts) ; position mémorisée au déplacement et gardée seulement si elle tombe sur un écran branché, sinon 16 px du coin haut gauche de l’écran principal.
- Participants nettoyés par le processus de bureau : 12 au plus, identifiants décimaux sans doublon, noms rognés à 32 caractères sans caractère de contrôle, avatar gardé seulement en `https://` ou sur `localhost` et `127.0.0.1`, `speaking` faux pour un micro coupé.
- Visible seulement si l’option est active et la liste non vide (l’interface envoie une liste vide hors appel) ; désactiver l’option détruit la fenêtre. Événement `rcord:overlay` (`{ locked, participants }`) vers la seule fenêtre `voice-overlay`, qui a sa propre capacité (`capabilities/overlay.json` : écoute d’événements et déplacement).
- Ne passe pas au-dessus d’un jeu en plein écran exclusif (mode « fenêtré sans bordure » requis).

## Activité et Session de jeu de l’application de bureau (J26)

Détection 100 % locale et facultative, dans un fil `rcord-activity` du processus de bureau, sans injection ni lecture de la mémoire d’un autre processus. Toutes les 5 s, et seulement si l’utilisateur l’a demandé :

- jeux : instantané Toolhelp (`CreateToolhelp32Snapshot`) des noms d’exécutables, comparé (sans tenir compte de la casse) à la liste des « Jeux enregistrés » ; aucun handle n’est ouvert sur un jeu. `QueryFullProcessImageNameW` (`PROCESS_QUERY_LIMITED_INFORMATION`) ne sert qu’à `list_running_apps`, au clic de l’utilisateur ;
- musique et vidéo : `GlobalSystemMediaTransportControlsSessionManager` de Windows (GSMTC, crate `windows`, appartement COM multithread), session courante d’abord, filtre « Spotify uniquement » (identifiant d’application qui contient `spotify`) ou « Tous les lecteurs médias » ; titre, artiste, album, lecture ou pause, type (vidéo ⇒ `watching`), et la frise : `started_at = LastUpdatedTime − Position`, `ends_at = started_at + (EndTime − StartTime)` ; sans frise exploitable, aucune heure. Une piste en pause ne produit pas d’activité.

| Commande | Arguments | Réponse |
| --- | --- | --- |
| `set_activity_watcher_config` | `enabledGames`, `enabledMedia`, `registeredGames: [{ name, executable }]` (50 au plus, exécutables `*.exe` sans chemin), `mediaFilter` (`spotify` ou `all`), `gameSession`, `shareActivity`, `invisible` | le dernier rapport connu |
| `activity_report` | aucun | `{ game, media, session, activities }` |
| `list_running_apps` | aucun | `[{ name, executable, path }]` : applications à fenêtre visible, sans les processus de l’interpréteur de commandes ni rcord |

- Événement `rcord:activity` : le rapport `{ game: { name, executable, startedAt } | null, media: { app, icon, title, artist, album, playing, video, startedAt, endsAt } | null, session: string | null, activities }`, émis seulement quand il change (une dérive de la frise de moins de 2,5 s n’est pas un changement). `activities` est déjà la liste publiable : vide si le partage est coupé ou si l’utilisateur est Invisible, jeu seulement si la détection des jeux est active, et chaque activité passée par la validation du serveur (heures retirées plutôt qu’une activité refusée).
- Événement `rcord:game-session` : `{ phase: "start" | "end", game }`. La session commence quand un jeu enregistré apparaît et que l’option est active, se poursuit si l’on passe d’un jeu enregistré à un autre, finit au premier passage sans jeu enregistré ou quand l’option est coupée.
- L’interface fait le reste : à `start`, elle mémorise (`rcord.gameSession`, lié au compte) les réglages qu’elle va changer et leur valeur d’avant, puis passe en « Ne pas déranger » (sauf si l’utilisateur est Invisible) avec les amis proches autorisés, active le mini-overlay vocal, baisse les effets sonores au volume choisi (40 % par défaut) et, si demandé, passe en appuyer-pour-parler ; à `end`, elle rétablit chaque réglage que l’utilisateur n’a pas retouché entre-temps. Au démarrage, une session mémorisée sans jeu en cours est rétablie.
- Envoi au serveur : `PRESENCE_UPDATE` (opcode 3, `activities`, `activities_in_guilds`), regroupé sur 1,5 s, renvoyé après `READY` et `RESUMED`. Rien ne part si « Partager mon activité » est coupé.

## Changements de protocole du jalon J3

1. Le SFU parle WebRTC (ICE-lite, DTLS-SRTP). Le protocole UDP en clair (paquets `JOIN`, `LEAVE`, `MUTE`, `PING`, RTP non chiffré, feedback TWCC lu par le SFU) est supprimé.
2. `POST /voice/join` renvoie `mode`. Nouvelle route `POST /voice/sfu`.
3. `VOICE_STATE_UPDATE` gagne `server_mute` et `server_deaf` ; `GUILD_CREATE` gagne `voice_states` ; nouvel événement `VOICE_MODE_UPDATE`.
4. Nouvelle permission `DEAFEN_MEMBERS` (bit 16) et route de modération `PATCH /guilds/{guild_id}/voice-states/{user_id}`.
5. Nouveaux réglages : `RCORD_VOICE_CONTROL_BIND` et `RCORD_VOICE_PUBLIC_ADDR` (SFU), `RCORD_VOICE_CONTROL_ADDR` (serveur).

## Changements de protocole du jalon J4

1. Nouvelle route `PATCH /voice/state` (`self_stream`, `self_video`), soumise à `STREAM`.
2. `VOICE_STATE_UPDATE` et l’opcode 4 gagnent `self_video`.
3. `POST /voice/sfu` accepte `publications` et des abonnements vidéo (`source`, `quality`).
4. Canal de contrôle : `OFFER` gagne `publications`, `stream`, `video` ; `STATE` gagne `stream`, `video` ; `STATUS` gagne `rooms` et les champs vidéo des participants.
5. Le SFU négocie VP8 et H.264, le simulcast à trois couches, et active l’estimation TWCC de `str0m`.

## Changements de protocole du jalon J10

1. `POST /voice/join` accepte `{ dm_id }` à la place de `{ guild_id, channel_id }` ; sa réponse gagne `dm_id`, et `guild_id` y devient nul pour un appel privé.
2. `VOICE_STATE_UPDATE`, `VOICE_MODE_UPDATE`, `VOICE_SIGNAL` et `VOICE_SPEAKING` : `guild_id` peut être nul et `dm_id` apparaît pour un appel privé ; l’opcode 4 accepte `dm_id` à la place de `guild_id` et `channel_id`.
3. Le jeton vocal code `guild_id = 0` pour un appel privé.
4. Nouveaux événements `CALL_RINGING`, `CALL_UPDATE`, `CALL_ENDED` ; `READY` gagne `calls`.
5. Nouvelles routes `POST /dms/{dm_id}/call/ring` et `POST /dms/{dm_id}/call/decline`.

## Changements de protocole du jalon J11

1. `StreamQuality` gagne `720p60`, `1080p60` et `1440p60`.
2. `publications` gagne `profile` et `track` (`audio` pour le son de l’écran) ; `subscriptions` gagne `track` ; trois publications au plus.
3. Relais : trame de type 4 (son de l’écran) ; les demandes `watch` survivent au départ de l’émetteur.
4. Nouvelles routes `POST /voice/token` et `POST /voice/soundboard`, routes des sons de serveur ; nouvel événement `VOICE_SOUNDBOARD` ; nouveaux types d’audit `sound_create` et `sound_delete`.
5. Canal de contrôle : `STATUS` gagne `screen_audio_frames_in`, `screen_audio_frames_out`, et `track` et `profile` dans `publishing` et `watching`.

## Changements de protocole du jalon J21

1. Aucun changement du protocole entre clients, serveur et SFU.
2. Application de bureau : commandes Tauri `list_capture_sources`, `start_native_capture`, `configure_native_capture`, `stop_native_capture` et flux local décrits dans « Capture native de l’application de bureau (J21) ».
3. Interface : 1440p à 30 i/s est publié sous le profil `1440p60` (mêmes débits plafonds), la capture étant cadencée à 30 i/s.

## Changements de protocole du jalon J24

1. `PATCH /voice/state` et l’opcode 4 acceptent `whisper_targets` ; `PATCH /voice/state` n’exige plus `self_stream` ni `self_video` quand `whisper_targets` est présent.
2. Nouvel événement `VOICE_WHISPER_UPDATE` ; `VOICE_SPEAKING` d’un émetteur qui chuchote ne part qu’à ses cibles.
3. Canal de contrôle : `OFFER` et `STATE` gagnent `whisper_targets` (facultatif, omis quand vide).
4. Relais : le micro d’un émetteur qui chuchote n’est relayé qu’à ses cibles.
5. Application de bureau : commandes Tauri `overlay_settings`, `set_overlay_enabled`, `set_overlay_locked`, `update_overlay_state`, `overlay_snapshot`, événement `rcord:overlay`, fenêtre `voice-overlay`.

## Changements du jalon J25

Aucun changement entre clients, serveur et SFU. Application de bureau seulement :

1. `plan_shortcuts` reçoit `{ pushToTalk, toggleMute, toggleDeafen }` : `toggleMute` et `toggleDeafen` ne sont plus des booléens mais des combinaisons (`Ctrl+Shift+M` : une lettre ou un chiffre se résout par caractère dans la disposition active ; `Ctrl+Alt+F9`, `KeyM` : les autres touches par position) ou `null` ; la réponse rend `{ pushToTalk, toggleMute, toggleDeafen }` (message d’erreur ou `null`) ; `rcord:shortcut` porte aussi `toggle-deafen`. L’interface envoie `Ctrl+Shift+M` par défaut pour le micro, comme l’ancien raccourci fixe.
2. `streaming_app_running` (booléen : OBS, Streamlabs, XSplit, Twitch Studio ou PRISM en cours, par un instantané des processus), appelée toutes les 15 s quand la détection du mode streamer est active.
3. `desktop_prefs` et `set_close_to_tray` (`{ closeToTray }`, fichier `desktop.json` du dossier de configuration) : coupé, fermer la fenêtre principale quitte l’application.

## Changements du jalon J26

Aucun changement entre clients et SFU. Gateway et API : opcode 3 étendu (`custom_status`, `activities`, `activities_in_guilds`), `PRESENCE_UPDATE` enrichi, `PUT /users/@me/status`, `GET /users/{id}/profile` (voir `gateway.md` et `rest-api.md`). Application de bureau : commandes `set_activity_watcher_config`, `activity_report`, `list_running_apps`, événements `rcord:activity` et `rcord:game-session` (section « Activité et Session de jeu de l’application de bureau »), features `Foundation`, `Foundation_Collections`, `Media` et `Media_Control` du crate `windows`.

## Capture native 60 i/s, flux multiples, incrustation, audio intelligent et Replay vocal (J29)

### Capture native en 1080p60

- Acquisition : Windows Graphics Capture (`Direct3D11CaptureFramePool::CreateFreeThreaded`, `GraphicsCaptureItem` par `IGraphicsCaptureItemInterop::CreateForMonitor` ou `CreateForWindow`) sur un périphérique D3D11 créé sur l’adaptateur qui possède l’écran visé (deux GPU sur le poste de mesure), curseur inclus, bordure jaune retirée quand Windows l’autorise (`GraphicsCaptureAccess::RequestAccessAsync(Borderless)` puis `SetIsBorderRequired(false)`), `SetMinUpdateInterval` réglé sur la cadence demandée. Chaque image arrivée est copiée dans une texture `STAGING` (`CopySubresourceRegion`), lue par `Map`. Le fil de capture s’inscrit dans l’appartement multithread et garde ce dernier vivant pour tout le processus (`CoIncrementMTAUsage`) : sans cela, la fin d’un fil audio ou vidéo démontait l’appartement sous les fils de WGC (violation d’accès observée en test).
- Repli GDI (ancien chemin de J21) si WGC est indisponible ou échoue en cours de route, ou si l’option « Capture de compatibilité (GDI) » des paramètres avancés est cochée (argument facultatif `legacyCapture: true` de `start_native_capture`). Une fenêtre réduite ou qui ne répond plus est toujours remplacée par son icône, une image par seconde.
- Cadence : échéances absolues (`Pacer`, tolérance d’un quart de période, recalage après un retard) et attentes sur un minuteur haute résolution (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`) ou sur l’événement d’arrivée d’image ; un écran à 239 Hz est ramené à 60 i/s. Un écran immobile n’envoie qu’une image répétée toutes les 200 ms (les nouveaux spectateurs reçoivent une image clé), une image nouvelle part dès son échéance.
- Conversion : BGRA vers I420 BT.709 plage limitée en une passe par paire de lignes, dans un tampon préalloué, sans allocation par image ; réduction bilinéaire à poids fixes (taps précalculés et réutilisés) quand la source dépasse la cible, et copie directe quand la cible est la source arrondie aux côtés pairs.
- Transport : le WebSocket local ne porte plus que des en-têtes quand la mémoire partagée est disponible. `start_native_capture` crée trois tampons `ICoreWebView2SharedBuffer` (fenêtre de crédits + 1), de la taille d’une image I420 de la plus grande cible (2560×1440 ou plus pour une fenêtre, l’écran ajusté à ces bornes pour un écran), les annonce à la page par `PostSharedBufferToScript` (lecture seule, données `{ "rcord_capture": <port>, "slot": <n> }`), et le fil vidéo écrit chaque image directement dans un emplacement libre. Sans mémoire partagée (navigateur, tests, WebView2 trop ancien) ou pour une image plus grande que l’emplacement, l’image part en entier dans le WebSocket comme en J21.
- Contrôle de flux : au plus 2 images en vol ; la page acquitte chaque image par un message texte, `1` pour une image en ligne, `s<emplacement>` pour une image en mémoire partagée (après la copie dans la `VideoFrame`). Sans crédit, la plus récente image remplace celle qui attend. Les tampons d’image sont recyclés (trois au plus), aucune réallocation en régime établi. Les trames WebSocket du serveur sont écrites directement depuis le tampon (en-tête RFC 6455 puis charge utile), les trames du client (masquées, 125 octets au plus) sont lues par le fil de garde : texte ou binaire = crédit, fermeture ou trame invalide = arrêt.
- Messages : en-tête de 16 octets inchangé ; nouveau genre 3 (image en mémoire partagée), mêmes champs que le genre 1 (format, largeur, hauteur, horodatage) et numéro d’emplacement en `u16` aux octets 6 et 7, sans charge utile ; l’emplacement contient le message complet de genre 1 (en-tête puis plans Y, U, V).
- Ticket : `credits` (2) et `shared_slots` (3, ou 0 sans mémoire partagée) s’ajoutent. Nouvelle commande `native_capture_stats` : rapport de la capture en cours ou de la dernière arrêtée (`backend` `wgc` ou `gdi`, taille, cadence demandée, `fresh`, `repeated`, `sent`, `superseded`, `sent_fps`, et pour `acquire`, `convert`, `send`, `interval` : `count`, `mean_ms`, `max_ms`). Le panneau « Détails » du dock affiche ces étapes et la copie côté page pendant un partage natif.
- Page : `VideoFrame` construite sans copie (`transfer` du tampon, `layout` des trois plans) pour une image en ligne, par copie depuis l’emplacement partagé sinon ; écriture dans le `MediaStreamTrackGenerator` limitée à deux images en attente.

### Flux multiples et incrustation

- La scène (`VoiceStage.svelte`) affiche jusqu’à 4 flux regardés, en grille partagée (deux colonnes) par défaut, ou un flux épinglé en grand (mode Focus) ; regarder un cinquième flux arrête le plus ancien qui n’est pas au premier plan. Chaque tuile a son volume (son de l’écran de 0 à 100 %, voix pour une caméra de 0 à 200 %), son plein écran et son incrustation.
- Incrustation dans un navigateur : `HTMLVideoElement.requestPictureInPicture()`.
- Incrustation dans `rcord.exe` : `window.open("about:blank#rcord-stream-pip", "rcord-stream-pip", …)` ; le gestionnaire `on_new_window` de la fenêtre principale ne crée, pour cette seule adresse, que la fenêtre Tauri `stream-pip` (sans bordure, toujours au premier plan, redimensionnable, hors de la barre des tâches) dans le même environnement WebView2 (`NewWindowResponse::Create`), toute autre ouverture partant toujours vers le navigateur par défaut. La page principale construit le contenu de la fenêtre et y attache le `MediaStream` du flux (même processus de rendu) ; style par `adoptedStyleSheets` (CSP `style-src 'self'`). Commandes `close_stream_pip`, `return_from_pip` (ferme et montre la fenêtre principale), `drag_stream_pip` (déplacement au bouton gauche). L’incrustation se ferme quand le flux n’est plus regardé et continue de jouer quand la fenêtre principale est dans la zone de notification.

### Audio intelligent à la réception

- Normaliseur : pour chaque participant concerné (réglage global « Normaliser automatiquement le volume des participants » ou « Normaliser le volume de <Nom> » au clic droit, gardés dans `localStorage` `rcord.normalize`), la lecture passe par Web Audio : source → gain automatique (mesure RMS toutes les 50 ms, cible −20 dBFS, +15 dB au plus, −12 dB au moins, montée en 1,5 s, descente en 250 ms, gel sous −55 dBFS) → compresseur-limiteur doux (seuil −6 dB, genou 6 dB, rapport 8, attaque 3 ms) → volume de l’utilisateur, sourdine, atténuation prioritaire. Chaîne chargée à la demande (`normalizer.ts`). Les voix relayées par le serveur (relais WebSocket) ne sont pas normalisées.
- Volumes par utilisateur : voir `rest-api.md`, `ui.user_volumes`.

### Replay vocal de 30 secondes

- Consentement : drapeau `allow_voice_replay` de l’état vocal, faux par défaut, posé par `PATCH /api/v1/voice/state` (`{ "allow_voice_replay": true }`), jamais par l’opcode 4 (un changement de micro ne touche pas au consentement). Il retombe à la sortie, à une nouvelle jonction et à un déplacement ; `VOICE_STATE_UPDATE`, `READY.voice_states` et les participants de `CALL_UPDATE` le portent (omis quand faux). Seul l’accord a son propre seau (120 par minute, 429 au-delà). Un retrait n’en a pas : il est appliqué et annoncé dès que la requête est reçue, et un retrait répété est annoncé de nouveau, 120 fois par minute au plus. La limite générale des requêtes de l’API vaut pour les deux ; un retrait refusé par elle est redemandé par le client chaque seconde. Le client le pose selon le réglage local « Activer le Replay vocal dans les salons » (`localStorage` `rcord.replay`) ou le choix fait pour le salon.
- Règle réciproque : un client ne garde un tampon que si son propre drapeau est confirmé par le serveur, et il n’y enregistre que les participants du même salon dont le drapeau est vrai (sa propre voix comprise, prise après la porte vocale et l’appuyer-pour-parler). Le SFU et le serveur ne voient aucun son : tout reste dans la mémoire du poste.
- Tampon : un anneau `Int16` de 30 s à 48 kHz par voix (`ReplayBuffer`), alimenté par un `AudioWorklet` sur la piste attribuée de chaque participant (jamais le mélange, jamais une piste sans propriétaire, jamais le son d’un écran), dans un `AudioContext` à 48 kHz. Chaque bloc est vérifié : propriétaire de la piste inchangé, participant pas en train de chuchoter vers moi, moi pas en train de chuchoter.
- Purge immédiate de la voix d’un participant qui retire son accord ou quitte le salon ; purge totale à son propre retrait, à la sortie du salon et à la perte du gateway. Une place du SFU qui change de propriétaire n’est relue qu’après 1,5 s : ce qui a été gardé avant reste à la personne qui parlait. Les blocs en vol d’une voix purgée sont rejetés (époque par voix).
- Badge « Replay actif » dans le dock dès qu’un participant du salon a le drapeau. « Sauvegarder les 30 dernières secondes » (`Ctrl+Alt+R` par défaut, modifiable) produit un WAV PCM 16 bits mono à 48 kHz (`replay-AAAA-MM-JJ-HHMMSS.wav`), téléchargé ; « Partager dans le salon texte » l’envoie avec le texte « Replay vocal des 30 dernières secondes » dans la conversation de l’appel privé, ou dans le salon texte ouvert du serveur vocal, à défaut le premier salon texte de ce serveur. Un replay qui contient la voix de quelqu’un d’autre ne sort qu’après une réponse du serveur sur les accords du salon (`POST /api/v1/voice/agreements`, voir « Clips vidéo d’un partage »), au téléchargement comme au partage, et une seconde fois juste avant le message. Un retrait vu entre-temps compte, même redonné. Sans réponse, si un accord tombe, ou si la connexion se coupe, rien n’est enregistré, l’envoi s’arrête, le fichier déjà envoyé est supprimé et l’interface le dit. Un replay de sa seule voix ne demande rien. Les voix relayées par le serveur ne sont pas enregistrées.
- Depuis J61b, le même accord couvre les clips vidéo, qui gardent jusqu’à 60 s de voix. Le texte du réglage le dit, et un accord donné avant ce changement est redemandé une fois (`terms: 2` dans `rcord.replay`) : sans nouvelle réponse, il vaut non.

### Clips vidéo d’un partage (J61b)

- Consentement au partage : drapeau `allow_stream_clips` de l’état vocal, faux par défaut, posé par `PATCH /api/v1/voice/state` (`{ "allow_stream_clips": true }`), jamais par l’opcode 4. Il se comporte comme `allow_voice_replay` : `VOICE_STATE_UPDATE`, `READY.voice_states`, `GUILD_CREATE.voice_states` et les participants de `CALL_UPDATE` le portent (omis quand faux), il retombe à la sortie, à une nouvelle jonction, à un déplacement et au retour d’une place suspendue, et en plus à l’arrêt du partage. Comme pour le Replay, un retrait n’est jamais refusé par le seau des accords. Le client le pose selon le réglage local « Autoriser les clips de mon partage » (`localStorage` `rcord.activity`, `clips.allowMine`), et seulement pour un partage isolé (voir plus bas).
- Le serveur transmet l’accord, il ne voit aucun clip : rien n’est ajouté au SFU ni au relais. Le client lit l’image et les voix après leur déchiffrement, aux mêmes endroits que le lecteur (piste du partage regardé, piste attribuée à chaque voix). L’accord est une règle de l’application : un client modifié pourrait toujours filmer son propre écran.
- Tampon : les 30, 45 ou 60 dernières secondes du partage isolé de l’utilisateur, ou du partage qu’il regarde si son auteur l’autorise, en VP8 (720p ou 1080p) dans un anneau de 64 Mio au plus ; un anneau de son par voix (10 au plus). Il ne vit que dans la mémoire de l’appareil. Les caméras ne sont jamais gardées.
- Voix : même règle réciproque que le Replay. Seules les voix dont le drapeau `allow_voice_replay` est vrai entrent dans le tampon, et seulement si celui de l’utilisateur est confirmé. Un chuchotement, reçu ou envoyé, n’y entre pas ; ce que la personne dit avant et après y reste.
- Partage isolé : seul un partage dont rcord a la preuve qu’il ne montre pas l’appel peut être gardé, et seul celui-là peut être autorisé aux spectateurs. Tout le reste est refusé, et l’interface dit pourquoi. La preuve vient de `start_native_capture`, dans `rcord.exe` sous Windows (champ `isolated` du ticket, lu au départ du partage). Une fenêtre est isolée si toutes ces conditions sont vraies : la liste des processus de Windows a pu être lue ; la fenêtre n’appartient ni à rcord, ni à un programme qu’il a lancé, ni à un programme qui l’a lancé ; son programme n’est pas un navigateur ou un moteur web connu et n’en a lancé aucun ; ce n’est pas l’hôte des applications du Microsoft Store (`applicationframehost.exe`), qui ne dit pas ce qu’il contient ; ce n’est pas un programme connu pour recopier un écran ou en montrer un autre (diffusion, bureau à distance, machine virtuelle, loupe : `SCREEN_PROGRAMS`) ; aucune classe de la fenêtre ni de ses enfants n’est celle d’un moteur web ; la filiation est sûre (un parent né après son enfant, une date illisible ou une boucle valent refus ; un parent déjà terminé finit la chaîne).
- Toujours refusés : un écran entier, tout partage fait dans un navigateur (onglet, fenêtre ou écran) ou par la capture de secours de WebView2, et tout système autre que Windows. Dans ces cas, l’utilisateur peut encore garder un clip du partage isolé de quelqu’un d’autre qu’il regarde et qui l’autorise.
- Son du partage : gardé avec l’image si c’est celui de la seule application partagée (`mode` = `application`), ou s’il n’y en a pas. Un partage dont le son peut contenir celui de l’appel est refusé en entier.
- Changement de source : depuis `rcord.exe`, la source d’un partage ne change pas en route, il faut arrêter puis choisir de nouveau ; dans un navigateur, « Partager cet onglet à la place » change d’onglet sans nouvel appel, et ce partage ne peut de toute façon pas être gardé en clip. Un seul partage démarre à la fois : un second lancé pendant que le premier attend est refusé, avec un message. Un partage ou une caméra dont le démarrage n’est pas fini quand la place vocale change (raccrochage, exclusion, déplacement, droit perdu, coupure, retour) est abandonné : la capture est arrêtée aussitôt, rien n’est publié dans le salon suivant, et `PATCH /voice/state` rend le drapeau s’il avait été demandé. L’utilisateur recommence s’il le veut. Un partage déjà démarré suit toujours un déplacement. Si le partage suivant n’est pas isolé, le client retire d’abord l’accord et ne publie l’image que quand il voit ce retrait confirmé ; sinon, au bout de 5 s, le partage ne démarre pas et l’interface le dit.
- L’accord est vérifié à chaque écriture dans le tampon et de nouveau à l’export, à l’enregistrement et pendant l’envoi. Sans connaissance, c’est un refus : un retrait, un départ, un déplacement, une suspension, un changement d’appareil, un arrêt du partage ou la perte du gateway arrête l’écriture et efface la voix ou le partage des autres du tampon et des clips pas encore envoyés, sans retour possible. Le partage de l’utilisateur reste, et sa voix aussi tant qu’il garde son propre accord. Un avis le dit quand c’est une coupure qui efface. Une piste du SFU qui change de propriétaire n’est relue qu’après 1,5 s.
- Avant d’enregistrer ou d’envoyer un clip qui contient quelqu’un d’autre, le client demande au serveur les accords du salon : `POST /api/v1/voice/agreements` avec `{ "nonce" }` (1 à 64 caractères ASCII imprimables), réservé à l’appareil qui tient la place vocale, 120 demandes par minute. Le serveur répond 202, puis envoie `VOICE_AGREEMENTS` à cette personne par le gateway (`channel_id`, `nonce`, `voice_replay`, `stream_clips`) : les listes sont lues dans le registre vocal, et l’événement suit la même file que `VOICE_STATE_UPDATE`, donc tout retrait déjà appliqué arrive avant lui. Le clip ne sort que si l’auteur du partage et chaque voix gardée sont dans ces listes, et si aucun retrait n’est arrivé entre-temps. Sans réponse en 3 s, le clip ne sort pas et l’interface le dit. Un clip qui ne contient que l’utilisateur n’attend rien.
- Clips gardés : 6 au plus et 220 Mio au plus, en mémoire, effacés à la déconnexion, au changement de compte, à la fermeture et au rechargement de la page.
- Fichier : WebM (VP8 et Opus à 48 kHz, stéréo), coupé sans réencodage à partir de l’image clé qui suit, le début seul étant réencodé pour une coupe exacte ; les parties coupées ne sont jamais dans le fichier. Boucle GIF muette de 6 s au plus (12 i/s, 480 px de large) en option.
- Envoi : seulement par l’action « Envoyer le clip », vers un salon où l’utilisateur peut joindre des fichiers ou une conversation privée, par la même route d’envoi que les pièces jointes ; dans une conversation secrète, le fichier est chiffré avant de partir.
- Auto-Clips (désactivés par défaut) : détection sur l’appareil, par le seul volume des voix accordées (plusieurs voix ensemble, rires, montée soudaine). Un moment repéré devient un clip en mémoire et un avis « Moment fort capturé — Éditer ? » ; délai minimal réglable entre deux propositions.
- Raccourci « Enregistrer un clip » : `Ctrl+Alt+C` par défaut, action `save-clip` des raccourcis personnalisés, qui peut être globale dans `rcord.exe`.
- Limites connues, que l’application ne peut pas voir :
  - un programme qui affiche des pages web par un moteur que rcord ne connaît pas, ou qui en ouvre une après le départ du partage ;
  - une fenêtre qui recopie un écran par un programme que rcord ne connaît pas : aperçu d’un logiciel de diffusion, bureau à distance, machine virtuelle, loupe ;
  - un fichier déjà publié, relu dans un lecteur vidéo ;
  - la voix des autres reprise par le micro de l’utilisateur (haut-parleurs) ;
  - un client modifié, ou une version de développement plus ancienne : l’accord engage les clients rcord à jour ;
  - un retrait que le serveur reçoit après avoir répondu à la vérification : la réponse vaut pour cet instant, pas après.

## Watch Together (J30)

- Dans tout salon vocal ou appel privé, un participant ouvre « Watch Together » depuis le dock vocal (bouton à triangle) et colle un lien YouTube : `POST /api/v1/voice/watch` `{ action: "start", url }` (voir `rest-api.md`). Les autres participants reçoivent `WATCH_STATE_UPDATE` et voient le badge « Watch Together en cours » ; un participant qui rejoint ou rouvre le panneau relit `GET /api/v1/voice/watch`.
- Chaque client lit la vidéo dans son propre lecteur `https://www.youtube-nocookie.com/embed/<id>?enablejsapi=1&origin=<page>&controls=0&autoplay=1&start=<s>` (attributs `allow`, `sandbox` et `referrerpolicy` de J18), piloté par `postMessage` : poignée de main `{"event":"listening"}` répétée jusqu’à `onReady` ou `initialDelivery`, puis `infoDelivery` (`currentTime`, `playerState`, `duration`, `videoData.title`) et les commandes `playVideo`, `pauseVideo`, `seekTo [s, true]`, `setVolume [v]`, `mute`, `unMute`. Aucun script tiers n’est chargé et la CSP n’a pas changé. Un voile transparent couvre le lecteur : la lecture ne se commande que par le panneau.
- Synchronisation : toutes les 500 ms, le client compare la position de son lecteur à `position_secs + (now - updated_at_ms)` où `now` est l’horloge du serveur estimée par l’aller-retour REST le plus court (jamais l’horloge locale) ; au-delà de 1,5 s d’écart, `seekTo` sur la position réelle, puis 1,2 s de répit. Rien n’est recalé pendant la mise en mémoire tampon. Un lecteur qui reste à l’arrêt 4 s pendant la lecture du salon est coupé (lecture muette permise par les navigateurs) et un bouton propose de rétablir le son.
- Volume local de 0 à 100 % par appareil (`localStorage` `rcord.watch.volume`), jamais transmis. Le contrôleur signale la durée et le titre à la première lecture, et tout participant la fin de la vidéo (`ended`), comptée une seule fois.

## Changements du jalon J61b

1. `VoiceStreamRequest` gagne `allow_stream_clips` (`is_empty` en tient compte) ; `VoiceStateEvent` et `CallParticipant` gagnent `allow_stream_clips` (omis quand faux).
2. `KeybindAction` gagne `save-clip`.
3. Le ticket de `start_native_capture` gagne `isolated` (booléen).
4. Un retrait de `allow_voice_replay` ou de `allow_stream_clips` ne compte plus dans les seaux `voice-replay` et `voice-clips` (seule la limite générale des requêtes peut encore répondre 429) ; `allow_stream_clips` retombe à l’arrêt du partage.
5. Nouvelle route `POST /voice/agreements` et événement `VOICE_AGREEMENTS`, envoyé à la seule personne qui demande, jamais à un robot.
6. Aucun changement du protocole de contrôle du SFU ni du relais.

## Changements du jalon J30

1. `POST /api/v1/voice/watch` et `GET /api/v1/voice/watch`, événement `WATCH_STATE_UPDATE` ; état Watch Together gardé dans le registre vocal et oublié avec le salon.
2. Une conversation secrète n’a pas d’appel : `POST /voice/join` avec son `dm_id` et `POST /dms/{id}/call/ring` répondent 400.
3. Aucun changement du protocole de contrôle du SFU ni du relais.

## Changements du jalon J29

1. `VoiceStreamRequest` gagne `allow_voice_replay` (`is_empty` en tient compte) ; `VoiceStateEvent` et `CallParticipant` gagnent `allow_voice_replay` (omis quand faux).
2. Flux local de la capture native : crédits, mémoire partagée WebView2, message de genre 3, champs `credits` et `shared_slots` du ticket, argument `legacyCapture`, commande `native_capture_stats`.
3. Commandes Tauri `close_stream_pip`, `return_from_pip`, `drag_stream_pip` et fenêtre `stream-pip`.
4. Aucun changement du protocole de contrôle du SFU ni du relais.

## Outils vocaux d’administration et voix prioritaire (J27)

- `PATCH /api/v1/guilds/{guild_id}/members/{user_id}/voice` est un alias de `PATCH /api/v1/guilds/{guild_id}/voice-states/{user_id}` (mêmes champs, mêmes permissions `MOVE_MEMBERS`, `MUTE_MEMBERS`, `DEAFEN_MEMBERS`, même hiérarchie). Pour `disconnect` et `channel_id`, le droit est relu dans le salon où la personne se trouve au moment d’agir, si elle a changé de salon entre-temps ; sans ce droit, la réponse est 403, que la personne soit en vocal ou non. Chaque changement est inscrit au journal d’audit sous son propre type : `member_server_mute`, `member_server_deafen`, `member_move`, `member_disconnect`.
- L’application ne change pas dans le SFU : `STATE` porte toujours `mute` (`self_mute` ou `server_mute`) et `deaf` (`self_deaf` ou `server_deaf`), et `OFFER` les mêmes drapeaux. Un membre déplacé alors qu’il est muet par le serveur le reste dans le salon d’arrivée : le drapeau vit sur l’état vocal et sur le membre (`guild_members.server_mute`), et la nouvelle offre au SFU le reprend. Le relais par WebSocket applique les mêmes règles.
- Voix prioritaire : drapeau `priority_speaking` de l’état vocal, posé par `PATCH /api/v1/voice/state` (`{ "priority_speaking": true }`), réservé aux salons vocaux de serveur et à la permission `PRIORITY_SPEAKER` (`1 << 19`), refusé (400) pendant un mute serveur. Il retombe au déplacement, au départ, au mute serveur et quand la permission est retirée (contrôle des états vocaux à chaque changement de rôles ou de réglages de salon). Le SFU ne le connaît pas.
- Atténuation (ducking) côté client : quand un autre participant du salon a `priority_speaking` et parle (`VOICE_SPEAKING`), l’interface multiplie le volume de lecture de tous les autres participants par 0,25, par paliers de 25 ms sur 250 ms, puis remonte de la même façon quand il se tait. Le facteur s’applique aux trois chemins de lecture : élément audio (pair-à-pair et SFU), amplification Web Audio au-delà de 100 % et relais. Les intervenants prioritaires qui parlent ne sont jamais atténués, et l’intervenant lui-même n’atténue personne chez lui. Raccourci local `Ctrl+Maj+P` (modifiable) et bouton à mégaphone du dock.

## Changements du jalon J27

1. `VoiceStreamRequest` gagne `priority_speaking` ; `VoiceStateEvent` gagne `priority_speaking` (omis quand faux).
2. `Permissions::PRIORITY_SPEAKER` (`1 << 19`) rejoint les permissions réglables par salon.
3. Nouvelle route `PATCH /api/v1/guilds/{guild_id}/members/{user_id}/voice` (alias) ; le type d’audit `member_voice_moderate` n’est plus écrit, remplacé par quatre types précis.
4. Aucun changement du protocole de contrôle du SFU ni du relais.

## Salons Conférence (J35)

- Une conférence (`kind: "stage"`) négocie toujours le SFU : `POST /voice/join` y rend `mode: "sfu"` même quand le SFU ne répond pas, et l’échec d’une offre n’y fait jamais basculer le salon en pair-à-pair ; sans SFU, la voix passe par le relais.
- Chaque état vocal d’une conférence porte un rôle de scène. Un auditeur est traité comme muet par le serveur : `SfuCommand::State` part avec `mute: true` (le moteur du SFU ne route pas son audio, sans changement de `rcord-voice`), le relais l’écarte (`MemberFlags.muted`), ses annonces de parole sont ignorées et ses signaux pair-à-pair ne sont pas relayés. `server_mute` reste la sourdine de modération, distincte.
- Une promotion ou une redescente change le rôle dans le registre, puis émet `VOICE_STATE_UPDATE`, l’état SFU et `STAGE_STATE_UPDATE` ; le relais relit les drapeaux à chaque trame.

## Salons vocaux enrichis (J38)

- « Rejoindre pour créer » : `POST /voice/join` vers un salon `is_temp_voice_generator` crée le salon temporaire du membre (ou reprend le sien) avant d’émettre le jeton vocal ; `channel_id` de la réponse, du jeton (`VoiceTokenClaims.channel_id`) et de `VOICE_STATE_UPDATE` désigne le salon temporaire, jamais le générateur. Le client suit la réponse et ne relance pas de jonction quand son propre état vocal arrive dans le salon créé pour lui. Si la jonction échoue après la création (débit, salon plein, erreur de base), le salon créé est supprimé aussitôt.
- Le registre vocal note chaque salon de guilde qui se vide (départ, déplacement, nouvelle jonction ailleurs, expulsion, déconnexion forcée) ; ces salons sont traités après l’annonce du départ : un salon temporaire vide est supprimé (`CHANNEL_DELETE`), sauf s’il attend encore une personne sortie par une coupure de son gateway (60 secondes, voir « Revenir n’est pas entrer »), le statut vocal d’un salon permanent vide est effacé (`VOICE_CHANNEL_STATUS_UPDATE` à `status` vide). Les salons temporaires vides laissés par un redémarrage du serveur sont supprimés par la minuterie de 15 secondes après 30 secondes de grâce.
- Le chat texte d’un salon vocal suit les permissions de ce salon et n’ajoute rien au canal de contrôle du SFU ni au relais.
- L’entrée vocale d’un membre qui n’a pas accepté le règlement du serveur est refusée (403 `40079`), comme pendant une exclusion temporaire.

## Changements du jalon J38

1. `Channel` gagne `voice_status`, `is_temp_voice_generator`, `temp_voice_owner_id`, `is_announcement` (omis par défaut).
2. Nouvelle route `PUT /api/v1/channels/{id}/voice-status` et nouvel événement `VOICE_CHANNEL_STATUS_UPDATE`.
3. `temp_owner_grants` : le propriétaire d’un salon temporaire y a `VIEW_CHANNEL`, `CONNECT`, `SPEAK`, `STREAM`, `MOVE_MEMBERS` et `PRIORITY_SPEAKER` (jamais `MUTE_MEMBERS` ni `DEAFEN_MEMBERS`, persistants à l’échelle du serveur) et peut déconnecter un membre sans `MANAGE_CHANNELS` de son salon.
4. Aucun changement du protocole de contrôle du SFU ni du relais.

## Suppression de bruit locale, qualité réseau, aperçus, floutage et raccourcis (J39)

- Suppression de bruit à trois réglages côté client : désactivée, standard (`noiseSuppression` du navigateur) ou avancée. L’avancée ouvre le micro sans le filtre du navigateur et le fait passer dans un `AudioWorklet` local (`noise-worklet.js`, processeur `rcord-denoise`) : trames de 512 échantillons recouvertes de moitié, fenêtres racine de Hann, estimation du plancher de bruit par bande, gain de Wiener à SNR a priori dirigé par la décision (plancher −20 dB), et atténuation de 12 dB des trames impulsives (bond d’énergie de 9 dB en 5 ms sur un spectre plat, comme une frappe de clavier) ; 10,7 ms de latence à 48 kHz. Le flux filtré remplace le micro pour l’envoi, la détection de la voix, l’indicateur de parole et le test du micro. Sans `AudioWorklet`, ou si le module ne se charge pas, le client retombe sur le filtre standard. Rien ne change sur le SFU ni le relais.
- Carte technique du dock vocal : `RTCPeerConnection.getStats()` sur la liaison SFU ou les liaisons pair-à-pair actives, chaque seconde, donne les débits audio et vidéo entrants et sortants (écart des `bytesReceived` et `bytesSent` des `inbound-rtp` et `outbound-rtp`), le codec actif (`codec` désigné par `codecId`) et le mode de transport (SFU, P2P ou Relais). Le relais WebSocket n’a pas de statistiques WebRTC. L’icône de barres passe au vert, au jaune ou au rouge selon le ping (150 et 400 ms), la perte (2 et 8 %) et la gigue (30 et 80 ms).
- Aperçu du direct : pendant un partage d’écran dans un salon de serveur, le client capture l’image toutes les 15 secondes (première capture 2,5 secondes après le début), la réduit à 320 × 180 au plus et l’encode en WebP puis en JPEG à qualité décroissante jusqu’à 25 Kio, puis l’envoie à `POST /voice/stream-preview` ; il s’arrête à la fin du partage. Dans un appel chiffré, aucun aperçu n’est capturé ni envoyé, et le serveur refuserait l’image.
- Floutage et arrière-plan virtuel de la caméra, entièrement locaux avant WebRTC : `MediaStreamTrackProcessor` et `MediaStreamTrackGenerator` quand ils existent (les images suivent la caméra même page cachée), sinon un canevas et `captureStream(30)`. Le masque de premier plan est une ellipse centrée sur le visage, élargie aux zones qui bougent (différence à un fond moyen sur une grille de 64 × 36, mémoire qui s’éteint en quelques secondes) ; aucun modèle de segmentation. Le fond est l’image floutée, une couleur unie ou une image choisie (gardée dans `localStorage`, 640 × 360 en JPEG).
- Raccourcis personnalisés : dans la fenêtre, touches et boutons de souris 3 à 5 (`mousedown`, `mouseup`, `auxclick` dont l’action par défaut est empêchée quand un raccourci correspond) ; dans l’application de bureau, un raccourci clavier `global` est enregistré par `RegisterHotKey` pendant un appel seulement, comme les raccourcis globaux fixes (commande Tauri `plan_custom_shortcuts` `{ binds: [{ id, combo }] }`, réponse `{ id: problème }`, événement `rcord:custom-shortcut` `{ id, pressed }` à l’appui et au relâchement), sans crochet clavier ni souris global ; les boutons de souris restent propres à la fenêtre.

## Suppression de bruit par IA, atténuation, arrière-plans segmentés, statut vocal et périphériques (J60)

Tout se passe sur l’appareil ; rien ne change au protocole de contrôle du SFU, au relais ni au jeton vocal.

- Quatrième réglage de suppression de bruit, « IA locale (RNNoise) » (`audioPrefs.aiNoise`) : `nnnoiseless` compilé en `wasm32-unknown-unknown` (`crates/rcord-denoise-wasm`, script `tools/scripts/build-denoise-wasm.sh`, empreinte dans `src/lib/audio/rcord-denoise.wasm.sha256`, vérifiée par la CI). Le module est chargé à la demande et compilé sur le fil principal, puis transmis par son port au processeur `rcord-denoise` de `noise-worklet.js`, qui passe alors du filtre spectral à RNNoise ; le worklet regroupe les quanta de 128 échantillons en trames de 480 à 48 kHz. Latence ajoutée : 928 échantillons, soit 19,3 ms (448 d’amorçage et une trame), affichée dans le test du micro et dans l’onglet « Connexion » du dock. Un module refusé (CSP, réseau), un contexte audio qui n’a pas pu s’ouvrir à 48 kHz ou un échec d’instanciation basculent sur le filtre spectral de J39 avec une ligne d’information.
- Atténuation des autres applications (application de bureau sous Windows) : commandes Tauri `set_attenuation { engaged, amount }` (0 à 100) et `release_attenuation`, acceptées de la seule fenêtre principale. Le client envoie `engaged` chaque seconde tant qu’une autre personne parle (ou vous-même, si l’option est cochée) ; sans nouvelle pendant 4 s, l’atténuation se relâche seule. Toutes les sessions audio actives des sorties de rendu sont baissées par `ISimpleAudioVolume`, sauf celles de `rcord.exe` et des `msedgewebview2.exe` qui en descendent ; les volumes d’origine sont écrits dans `attenuation.json` (dossier de configuration de l’application) avant toute baisse et rendus à la fin de l’appel, à la fermeture et au démarrage qui suit un plantage ; un volume changé à la main pendant l’atténuation est gardé. Le journal tient un relevé par application : volume d’origine, plus bas niveau déjà écrit et niveau demandé ; tout volume posé par rcord est un multiple de 0,005 plus 0,0007, ce qui le distingue d’un réglage de la personne. Une fenêtre nouvelle qui porte un volume de rcord reçoit le volume d’origine de son application. Le relevé d’une application vit encore 12 s après sa dernière remise, le temps que Windows enregistre le volume ; celui d’une application fermée pendant la baisse reste jusqu’à sa réouverture, relue toutes les 5 s pendant 5 minutes, puis toutes les 60 s. `set_attenuation` répond `false` quand le journal ne peut pas être écrit : rien n’est alors baissé, et les réglages le disent. Fonction expérimentale.
- Arrière-plans de caméra : la personne est détectée par MediaPipe Selfie Segmenter (`@mediapipe/tasks-vision` 0.10.21, modèle `selfie_segmenter_landscape.tflite` servi par l’instance) dans un Worker, sur une image réduite à 256 × 144 au plus, 15 fois par seconde ; le masque est lissé puis composé avant WebRTC. Effets : aucun, flou léger, flou fort, couleur unie, image personnelle (IndexedDB `rcord-camera`, jamais envoyée) et six fonds dessinés sur l’appareil. Au-delà du budget d’une image (66,7 ms) pendant 3 s, ou si le modèle ne démarre pas, le masque par mouvement de J39 prend le relais avec une ligne d’information et le bouton « Réessayer la détection de la personne ».
- Statut de salon vocal : 64 caractères au plus (au lieu de 80), passé par AutoMod (refus 400 `40034`) ; le balayage périodique du serveur (toutes les 15 s) efface aussi un statut resté sur un salon permanent vide, par exemple après un redémarrage, avec le même `VOICE_CHANNEL_STATUS_UPDATE` sans `user_id`.
- Icônes de périphériques : type déduit du libellé de `enumerateDevices` et, dans l’application de bureau, du facteur de forme WASAPI (commande `audio_form_factors`, nom et facteur de chaque sortie et entrée active) ; rien n’est envoyé aux autres participants.

## Voix des robots (J45)

Un robot n’ouvre pas de session WebRTC : il pousse des paquets Opus déjà encodés vers `rcord-server`, qui les relaie selon le mode du salon. Il n’entend jamais le salon (aucune voix humaine ne lui est envoyée, ni par le SFU ni par le relais).

1. **Jonction.** Opcode 4 du gateway (voir `gateway.md`), puis `VOICE_SERVER_UPDATE` avec un ticket de 32 octets aléatoires (64 caractères hexadécimaux), à usage unique, valable 60 secondes, lié au robot et au salon ; le serveur n’en garde que l’empreinte SHA-256. Il ne dépend pas de `RCORD_VOICE_TOKEN_SECRET` et n’est pas interchangeable avec le jeton vocal d’une personne.
2. **Connexion audio.** WebSocket `GET /api/v1/voice/bot` (mêmes règles d’ouverture que le relais, compté dans `RCORD_MAX_WS_CONNECTIONS`), premier message texte sous 5 secondes : `{ "op": "hello", "token": "Bot <jeton>", "ticket": "<ticket>" }`. Le jeton du robot est vérifié, puis le ticket (consommé même s’il est faux), l’état vocal du robot dans ce salon et `SPEAK`. Réponse `{ "op": "ready", "user_id", "channel_id", "mode", "frame_ms": 20, "packet_max_bytes": 1276, "frames_per_second": 50 }`, ou `{ "op": "error", "message" }` puis fermeture. Une seconde connexion du même robot remplace la première.
3. **Audio.** Chaque message binaire est un paquet Opus d’exactement 20 ms (RFC 6716 : octet TOC, codes 0 à 3, une trame de 1 275 octets au plus, d’où 1 276 octets avec le TOC) ; 50 par seconde avec une rafale de 10, 64 Kio par seconde. Un paquet hors format, trop long ou de trop est jeté sans être mis en file ; au-delà de 250 refus en 10 secondes la connexion est fermée (`{ "op": "error", "message": "too many refused frames" }`). Un robot rendu muet (lui-même ou un modérateur) n’émet rien. Le serveur horodate lui-même les paquets (pas de 20 ms, recalage après une pause) et annonce `VOICE_SPEAKING`. Il envoie `{ "op": "listeners", "count" }` quand le nombre d’auditeurs (personnes non sourdes du salon) change.
4. **Routage.** En mode `sfu`, `rcord-server` ouvre vers `rcord-voice` un flux persistant : une ligne d’enveloppe `SfuEnvelope` scellée par HMAC-SHA256 sous le contexte `rcord.voice.feed.open.v1` portant `SfuFeedOpen` `{ user_id, channel_id, mute }`, la réponse scellée habituelle, puis des trames `[longueur u16 gros-boutiste][paquet]` (longueur 0 : maintien, toutes les 10 secondes). Le SFU crée un injecteur, sans `Rtc` : les navigateurs s’abonnent au robot comme à tout participant (`subscriptions: [{ mid, user_id }]`) et reçoivent son Opus par leur propre session DTLS-SRTP, donc avec leur volume par participant et leur sourdine locale ; les auditeurs en sourdine sont écartés, `STATE` (mute) et `DISCONNECT` s’appliquent à l’injecteur, qui compte dans les 64 places du salon, apparaît dans `STATUS` avec `injected: true` et disparaît à la fermeture du flux, après 30 secondes sans trame ni maintien, ou après 60 secondes d’inactivité. Le robot est alors marqué « WebRTC » dans le relais, qui ne lui sert qu’à joindre les clients sans WebRTC. En mode `p2p` (ou si le flux vers le SFU échoue, nouvel essai après 2 secondes), le robot est un membre « émetteur seul » du relais de `rcord-server`, marqué sans WebRTC : ses paquets partent vers chaque personne du salon connectée au relais, et l’interface ne tente jamais de pair-à-pair avec lui.
5. **Départ et nettoyage.** Opcode 4 avec `channel_id: null`, fermeture du gateway, perte de `SPEAK`, `CONNECT` ou `VIEW_CHANNEL`, déconnexion ou déplacement par un modérateur (le robot reçoit alors un nouveau `VOICE_SERVER_UPDATE` pour le salon d’arrivée) : `voice_state::leave` ou `moved` retirent l’état ; aucune trame reçue ensuite n’est transmise, la connexion audio se ferme en 100 ms environ et entraîne la fermeture de l’injecteur. Une connexion audio ne vaut que pour l’occupation qui l’a ouverte.

Depuis J50a, un robot occupe un salon vocal **par serveur** (voir ci-dessous).

## Voix des robots sur plusieurs serveurs (J50a)

- **Sièges.** Le registre vocal indexe une personne par utilisateur (un seul salon à la fois, comme avant) et un robot par couple (robot, serveur). Rejoindre un autre salon du même serveur déplace le siège ; rejoindre un salon d’un autre serveur ouvre un second siège sans fermer le premier.
- **Tickets et sessions.** Un ticket (`VOICE_SERVER_UPDATE`) est lié au couple (robot, serveur) ; un même robot garde un ticket en attente et une connexion `GET /api/v1/voice/bot` par serveur. Un `hello` avec un ticket inconnu brûle tous les tickets en attente du robot. L’opcode 4 avec `guild_id` et `channel_id: null` ne ferme que le siège de ce serveur ; sans `guild_id`, tous.
- **SFU.** `rcord-voice` indexe les injecteurs par (utilisateur, salon) : `SfuFeedOpen` dans un autre salon ne remplace plus le flux du premier ; `STATE` vise le couple (utilisateur, salon) et `DISCONNECT` avec `channel_id` ne ferme que ce flux (sans `channel_id`, tous ceux de l’utilisateur).
- **Plafond global.** `RCORD_BOT_VOICE_MAX` (1 à 256, 16 par défaut ; lu au démarrage, valeur invalide = arrêt) borne le nombre total de sièges de robots de l’instance ; au-delà, `VOICE_STATE_REFUSED` `40088`. Les plafonds de 2 robots par salon et de 4 robots en vocal par propriétaire d’applications restent.
- **Fermeture.** Départ ou exclusion du robot d’un serveur, déconnexion par un modérateur (`PATCH /guilds/{id}/voice-states/{robot}` `{ disconnect: true }`), perte de `CONNECT`, `SPEAK` ou `VIEW_CHANNEL` : seul le siège de ce serveur se ferme (`VOICE_STATE_UPDATE` avec `channel_id: null`, flux SFU et session audio fermés) ; les autres continuent.
- **Interface.** Les clients gardent les sièges d’un robot par serveur et affichent celui du serveur ouvert (ou de l’appel en cours).

## Relais TURN (J48)

`rcord-server` peut transmettre aux navigateurs un serveur TURN auto-hébergé (coturn) : `RCORD_TURN_URLS` (quatre `turn:`/`turns:` au plus), `RCORD_TURN_SECRET` (32 octets au moins, partagé avec `static-auth-secret` de coturn) et `RCORD_TURN_TTL_SECS` (60 à 172 800 s, 86 400 par défaut). Tous vides : comportement d’avant J48. L’un sans l’autre empêche le démarrage.

- Identifiants : `POST /voice/join` renvoie `turn: { urls, username, credential, ttl_secs, expires_at }` avec `username = "<expires_at>:<user_id>"` et `credential = base64(HMAC-SHA1(secret, username))` (base64 standard, avec remplissage). Le secret ne quitte jamais le serveur ; un identifiant expiré est refusé par coturn, y compris au rafraîchissement d’une allocation : la durée de vie doit couvrir un appel.
- Usage : le client ajoute `{ urls, username, credential }` à `iceServers` de chaque `RTCPeerConnection`, en mode `sfu` (le navigateur joint alors le candidat hôte du SFU à travers l’adresse relayée ; ICE-lite accepte ces requêtes STUN comme les autres) comme en mode `p2p`.
- Repli : sans TURN, ou quand TURN échoue, le relais WebSocket de `rcord-server` prend le relais comme avant ; le délai de grâce avant de déclarer WebRTC injoignable passe de 4 à 8 s quand TURN est configuré (allocation TCP ou TLS plus lente). L’onglet « Connexion » du dock affiche « via TURN (UDP|TCP|TLS) » quand la paire choisie utilise un candidat relayé.
- Sécurité : le média reste chiffré DTLS-SRTP entre le navigateur et son pair (ou le SFU) ; coturn ne voit que des paquets chiffrés. `denied-peer-ip` sur les plages privées, avec `allowed-peer-ip` pour l’adresse du SFU, l’empêche de servir de pont vers le réseau local (`docs/guide-admin.md`, section 17).

## Simulcast adaptatif par spectateur, codecs et plafonds (J61a)

### Couches et choix du spectateur

Chaque partage et chaque caméra publiés en SFU arrivent en trois couches `rid` (`low` 360p, `mid` 720p, `high` à la résolution du profil, inactive pour les profils 720p) ; le SFU n’en transcode aucune et en relaie une seule par spectateur. Plans des débits et des seuils (`LayerPlan` de `simulcast.rs`) : `1440p30` 400, 2 500 et 8 000 kbit/s, seuils 1 200 et 5 400 ; `2160p30` 600, 3 000 et 14 000, seuils 1 500 et 9 500 ; `2160p60` 800, 4 500 et 20 000, seuils 2 200 et 13 500 ; les autres profils gardent ceux de J11.

`StreamQuality` gagne `1440p30`, `2160p30`, `2160p60` (profils d’émission) et `high`, `medium`, `data_saver` (choix du spectateur, `VIEWER_CHOICES` avec `auto`). Un abonnement porte toujours `quality` ; `requested_layer` en tire la couche voulue : `data_saver` donne `low`, `medium`, `720p30` et `720p60` donnent `mid`, `high` et les profils 1080p et plus donnent `high`, `auto` laisse le SFU choisir. Un choix manuel l’emporte sur l’estimation, dans la limite des couches reçues et des plafonds de l’instance.

### Choix automatique (`LayerSelector`)

Chaque abonnement tient des signaux de lien (`LinkSignals`) : l’estimation de débit descendant de `str0m` (`EgressBitrateEstimate`), la perte en pour mille et l’attente, soit le RTT courant moins le plus petit RTT vu par la session (`PeerStats`). Le lien est encombré dès 100 ‰ de perte ou 150 ms d’attente, sain sous 20 ‰ et 75 ms.

- Première sélection : `select_layer` sur l’estimation, bornée par le plafond.
- Descente rapide : après 500 ms d’encombrement continu, une couche de moins ; l’attente avant de remonter double (jusqu’à 8 fois 3 s).
- Montée prudente : après 3 s de lien sain (multipliées par l’attente), une couche de plus, sans attendre l’estimation : celle de `str0m` suit le débit déjà envoyé et ne monterait jamais seule ; l’attente revient de moitié vers 1 toutes les 30 s sans recul.
- Plafond : la couche de la qualité choisie et le plafond par couche ; s’y ajoute la part de sortie quand la répartition expérimentale est réglée (« Plafonds de l’instance »), jamais sinon.
- Bascule : le SFU attend une image clé de la couche visée avant de changer ; il la demande par PLI, puis par FIR après 3 PLI restés sans image clé.

### Codecs

Le client annonce `codecs: { send: [...], receive: [...] }` dans sa première offre (`POST /voice/sfu`), chaque liste sans doublon, ordonnée parmi `av1`, `vp9`, `h265`, `h264`, `vp8` (8 entrées au plus ; une liste invalide, ou une liste sans `sdp`, répond 400). La liste reste fixée pour toute la session : une offre suivante ne la change pas. Sans liste (ancien client), le SFU suppose `h264` et `vp8`.

Le client web n’annonce à l’émission que H.264 et VP8 (`SIMULCAST_SEND` de `videoCodecs.ts`) : dans Chrome, à travers `rcord-voice`, VP9 et AV1 n’envoient que leur couche basse, H.264 et VP8 les trois (mesuré au scénario de J61a). Il annonce en réception tout ce que le navigateur décode. Pour chaque vidéo publiée, `agreed_codec` prend le premier codec de l’ordre `av1`, `vp9`, `h265`, `h264`, `vp8` que l’émetteur encode et que chaque spectateur abonné et connecté décode (`vp8` à défaut). Quand ce codec change (arrivée d’un spectateur incapable, départ du dernier), l’émetteur reçoit l’événement `VOICE_CODEC_UPDATE` `{ channel_id, source, codec }` (passerelle, jamais envoyé aux robots), met ce codec en tête de ses préférences et renégocie ; la réponse à `POST /voice/sfu` porte aussi `codecs` (les mises à jour de l’appelant) et `limits`. Les spectateurs restent sur l’ancien codec jusqu’à la première image clé du nouveau. Un retour vers un meilleur codec n’a lieu qu’une fois par 30 s et par vidéo (`CODEC_UPGRADE_SPACING`) ; le passage vers un codec que tous décodent, lui, est immédiat. Un retour retenu part au premier changement du salon après ces 30 s, ou au relevé que le serveur fait toutes les 15 s (`SfuCommand::Codecs`). Chaque retour défait par un nouveau repli double l’attente du suivant (60, 120, 240, puis 480 s au plus) : le nombre de changements reste donc borné.

### Plafonds de l’instance

`RCORD_VOICE_LAYER_MAX_KBPS` (100 à 50 000) et `RCORD_VOICE_EGRESS_MAX_KBPS` (500 à 10 000 000), lus par `rcord-voice` au démarrage ; vides ou `0`, pas de plafond, toute autre valeur arrête le SFU.

**Plafond par couche.** Le débit de chaque couche est mesuré par fenêtre d’une seconde ; une couche au-dessus de 120 % du plafond pendant deux fenêtres est écartée, la couche basse restant toujours relayée. Le client lit `limits.layer_kbps` dans la réponse à `POST /voice/sfu` et borne chaque encodage à ce plafond (`instanceCapped` de `sharePresets.ts`) : la couche haute n’est plus écartée par le relais, elle est envoyée moins lourde.

**Sans plafond de sortie (par défaut).** Le relais ne calcule aucun niveau, ne compte aucun abonnement et n’en tire aucun plafond : la couche d’un spectateur ne dépend que de sa qualité, de son lien, des couches que l’émetteur envoie et du plafond par couche. `budget_kbps` est absent de l’état de chaque participant.

**Répartition du plafond de sortie (expérimentale, déconseillée : la qualité reçue par des spectateurs peut baisser sans raison visible).** Seulement quand `RCORD_VOICE_EGRESS_MAX_KBPS` est réglé ; `rcord-voice` l’annonce alors par un avertissement au démarrage. Le plafond est réparti entre les abonnements vidéo par un niveau d’eau (`budget_kbps`, le même pour chaque participant, recalculé à chaque changement du salon et chaque seconde) : seul compte un abonnement auquel le relais a envoyé une image depuis moins de 2 s, vers une vidéo publiée dans le salon du spectateur et allumée par son émetteur. Il demande le débit de la couche que sa qualité demande (la plus haute couche vivante en Auto ou Haute, la moyenne ou la basse sinon), calculé sur les octets reçus pendant la dernière fenêtre d’une seconde. Tant que le niveau ne compte pas un abonnement, celui-ci ne reçoit que la couche basse ; la première image envoyée fait recalculer le niveau au `tick` suivant, et un spectateur Auto resté plus de 2 s sans image met plusieurs secondes à retrouver sa couche. Cette répartition a des défauts connus, non corrigés, dont le détail de sécurité est suivi hors dépôt (SO-008 et SO-009) : ni la part de chacun ni le respect exact des plafonds ne sont garantis.

### Statistiques : `GET /api/v1/voice/sfu/stats`

Réservé à l’appelant connecté en SFU à un salon : 404 hors d’un salon, hors SFU ou sans session ; 45 requêtes par minute (429 au-delà) ; 503 si le SFU ne répond pas. Réponse : `SfuParticipantStatus` de l’appelant seul (`downlink_kbps`, `loss_permille`, `budget_kbps`, `watching` avec `quality`, `layer` et `codec` de chaque partage regardé, `publishing` avec `codec`, `layers`, `layer_kbps`, `audience` par couche et `capped`). Aucune donnée d’un autre participant n’y figure, hormis l’identifiant de ceux qu’il regarde ; `budget_kbps`, absent par défaut et commun à toute l’instance quand `RCORD_VOICE_EGRESS_MAX_KBPS` (expérimental, déconseillé) est réglé, reflète alors la demande vidéo de l’ensemble des salons, sans dire de qui ni d’où elle vient. L’onglet Connexion du dock vocal l’interroge toutes les 2 s.

## Groupe MLS de chaque salon vocal (J62a)

- Chaque salon vocal et chaque appel privé a un groupe MLS (RFC 9420) dont les participants humains sont membres : à chaque connexion vocale, le client charge le module WebAssembly `rcord-mls-wasm` (à la demande, hors du paquet de démarrage), tire une clé de session vocale et publie un paquet de clés par l’opcode 17. Le serveur sert de service de livraison et d’expéditeur externe : il signe les propositions d’ajout et de retrait, désigne le membre qui engage chaque lot (le plus ancien arrivé d’abord, puis ceux qui ont reculé), retient le premier Commit valide de l’époque et distribue Commit et Welcome. Référence complète : [voice-e2ee.md](voice-e2ee.md).
- Depuis J62b, un salon vocal ou les appels d’une conversation peuvent être réglés sur « Chiffré (expérimental) » : voix, caméra, écran et son d’écran partent alors chiffrés trame par trame avec les clés de ce groupe, par le SFU comme en P2P. Le SFU jette et compte (`frames_dropped`) toute trame sans marqueur de chiffrement dans un tel appel (une trame vide, que Chrome envoie pour mesurer le débit, est jetée sans être comptée). Depuis J62c, le relais WebSocket transporte ces mêmes trames, et ne transporte qu’elles. Le réglage de départ est « Non chiffré » : rien n’y change. Format, droit d’envoyer, relais, code de l’appel et limites : `voice-e2ee.md`, sections 10 à 17.
- Sont hors groupe : les robots vocaux (opcodes 17 à 21 ignorés, aucun événement `VOICE_MLS_*`), les places de salon de conférence (refus `unsupported`) et les clients dont le module n’a pas pu se charger.
- Mode développeur : l’onglet Connexion du dock vocal montre l’état de synchronisation du groupe, l’époque, le nombre de membres et le début de l’authentificateur d’époque, identique chez tous les membres d’une même époque.
- Le serveur garde ses salles MLS en mémoire, comme les états vocaux ; il les compare aux états vocaux à chaque message MLS et une fois par seconde, et oublie la salle d’un salon vide.
