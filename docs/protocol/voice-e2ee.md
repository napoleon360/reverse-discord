# Chiffrement de bout en bout de la voix : groupe MLS et trames d’un appel

Ce document est la référence du chiffrement de bout en bout de la voix et de la vidéo de rcord. Il décrit l’accord de clés de groupe livré en J62a : tous les participants d’un salon vocal ou d’un appel privé partagent un groupe MLS (RFC 9420) à jour, dont le secret de chaque époque n’est jamais connu du serveur. Depuis J62b, un salon vocal ou les appels d’une conversation peuvent être réglés sur « Chiffré (expérimental) » : chaque trame de voix, de caméra, d’écran et de son d’écran y est alors chiffrée sur l’appareil qui l’envoie avec une clé tirée de ce groupe, et le serveur la relaie sans la lire (sections 10 à 13). Depuis J62c, le relais WebSocket transporte ces mêmes trames (section 14), chaque participant peut lire un code de l’appel et la liste de ceux qui détiennent les clés (section 15), et l’appareil retient les salons qu’il a vus chiffrés (section 16). Le réglage de départ reste « Non chiffré ». L’interface parle toujours de fonction expérimentale et n’annonce jamais un appel vérifié : la comparaison des codes reste à faire par les personnes.

Code : `crates/rcord-mls` (logique de client et service de livraison, natif), `crates/rcord-mls-wasm` (liaison `wasm-bindgen` pour l’interface), `crates/rcord-proto/src/voice_mls.rs` (messages du gateway et bornes), `crates/rcord-server/src/gateway/voice_mls.rs` (salle MLS de chaque salon), `apps/desktop/ui/src/lib/voiceMlsDriver.ts` (automate du client de l’interface) et `apps/desktop/ui/src/lib/voiceMls.ts` (chargement du module et branchement au gateway). Trames : `apps/desktop/ui/src/lib/frameCrypto.ts` (format), `frameVault.ts` (clés, compteur, rejeu), `voiceCryptoWorker.ts` (transformation des trames), `mediaGate.ts` et `mediaCipher.ts` (droit d’envoyer), `crates/rcord-mls/src/frames.rs` (même format en Rust, pour les essais) et `docs/protocol/voice-frames-vectors.json` (vecteurs communs).

## 1. Rôles

| Rôle | Qui | Clé |
| --- | --- | --- |
| Membre | client vocal humain (navigateur ou application de bureau) dont le module MLS s’est chargé | clé de session vocale Ed25519 tirée dans le module WebAssembly à chaque connexion vocale, jamais exportée ; identité MLS = identifiant de l’utilisateur sur 8 octets gros-boutistes |
| Service de livraison et expéditeur externe | `rcord-server` | clé d’instance Ed25519 tirée au premier message MLS reçu par le serveur et gardée en mémoire seulement ; identité `rcord-voice-ds` ; seul expéditeur externe du groupe (index 0) |
| Engageur désigné | le premier de l’ordre de passage (section 4) parmi les membres qui ont une feuille dans le groupe : le plus ancien arrivé, tant que personne n’a reculé | sa clé de session vocale |
| Fondateur | le premier du même ordre parmi les participants qui ont publié un paquet de clés, quand le salon n’a pas de groupe | sa clé de session vocale |
| Hors groupe | robots vocaux, SDK, clients qui ne publient pas de paquet de clés (module refusé ou ancien client) | aucune |

Le serveur ordonne les messages, les valide et les distribue ; il signe les propositions `Add` et `Remove`, mais il n’a jamais de feuille dans l’arbre et ne peut donc dériver aucun secret du groupe.

## 2. Paramètres MLS

- MLS 1.0, suite `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519` (0x0001, la suite obligatoire de la RFC), bibliothèque `openmls` 0.9 avec `openmls_rust_crypto`. Un paquet de clés, un groupe ou un Welcome d’une autre suite est refusé par le serveur et par les clients.
- Identifiants de type `basic` ; l’identité d’un membre est son identifiant d’utilisateur (8 octets gros-boutistes), celle du serveur `rcord-voice-ds`.
- Messages de contrôle (propositions, Commit) en `PublicMessage` : le serveur suit le groupe par un `PublicGroup` d’`openmls` et vérifie chaque Commit. Aucun message applicatif MLS n’est jamais envoyé.
- Le Welcome porte l’arbre (`ratchet_tree` dans le GroupInfo chiffré).
- Contexte du groupe : extension `external_senders` égale à la seule clé du serveur.
- `group_id` de 16 octets : identifiant du salon (8 octets gros-boutistes) suivi de 8 octets tirés au hasard par le serveur à chaque fondation, si bien que deux groupes successifs d’un même salon ne se confondent jamais.
- 64 membres au plus (`GROUP_MEMBERS_MAX` de `rcord-mls`), la taille d’une salle du SFU ; au-delà, le paquet de clés est refusé `group_full`.
- Une feuille, qu’elle vienne d’un paquet de clés, du fondateur ou du chemin d’un Commit, ne porte aucune extension et ne dépasse pas 256 octets sérialisés (`LEAF_NODE_MAX_BYTES` de `rcord-mls`), si bien que le Welcome d’un groupe de 64 membres tient dans la borne de l’opcode 18 ; la feuille d’un client à jour en fait 176 dans un paquet de clés et 193 après un Commit.

## 3. Messages du gateway

Tous les champs binaires sont en base64 standard (avec remplissage). Les bornes portent sur les octets décodés ; un champ trop long, mal encodé ou un message illisible est refusé.

### Du client vers le serveur

| Opcode | Nom | Charge | Borne |
| --- | --- | --- | --- |
| 17 | Voice MLS Key Package | `{ "key_package" }` : `MLSMessage` portant un `KeyPackage` signé par la clé de session vocale | 2 048 octets |
| 18 | Voice MLS Commit | `{ "epoch", "commit", "welcome"? }` : `epoch` est l’époque sur laquelle le Commit s’appuie ; `welcome` est obligatoire si le lot ajoute quelqu’un, interdit sinon | Commit 12 288 octets, Welcome 32 768 octets |
| 19 | Voice MLS Group Info | `{ "group_id", "group_info", "ratchet_tree" }` : réponse du fondateur, GroupInfo signé de l’époque 0 et arbre à une feuille | 4 096 octets chacun |
| 20 | Voice MLS Failure | `{ "group_id", "epoch" }` : signale que le Commit ou le Welcome qui a ouvert l’époque `epoch` de ce groupe n’a pas pu être traité (section 4, « Signalements ») | `group_id` de 16 octets exactement |
| 21 | Voice MLS Withdraw | aucune : le client dont le module s’est arrêté retire son paquet de clés ; les autres s’accordent sans lui jusqu’à son prochain paquet ; s’il était désigné pour fonder ou engager, il passe derrière les autres, comme après un délai manqué | aucun champ |

Débit par compte : 10 paquets de clés d’avance, puis un toutes les 10 s, et 20 messages des opcodes 18, 19, 20 et 21 par 10 s, partagés par toutes les sessions qui tiennent tour à tour la place vocale du compte ; au-delà, refus `rate_limited`. Ces trames comptent aussi dans le seau général du gateway. Les cinq opcodes sont réservés aux sessions humaines : une session de robot les ignore. Ils ne valent que pour la session qui tient la place vocale du compte : une trame d’une autre session du même compte est ignorée sans réponse et ne compte pas dans ce débit ; un compte qui n’est dans aucun salon vocal reçoit le refus `not_in_voice`, et ses trames comptent dans un seau à part, si bien qu’elles n’entament pas le débit de la place qu’il prendra.

### Du serveur vers le client

Chaque événement porte `channel_id` (le salon vocal ou le MP de l’appel) et `to`, la clé de signature publique de la session vocale destinataire : un onglet ou un appareil du même compte qui n’a pas publié cette clé ignore l’événement. Seules exceptions : un refus prononcé à l’admission d’une trame (débit, hors salon, trame illisible, clé d’instance indisponible, aucun groupe) part sans `to`, et sans `channel_id` quand l’auteur n’est dans aucun salon, vers la seule connexion qui a envoyé la trame ; un refus prononcé par une salle qui n’a pas de clé à nommer (paquet de clés illisible, autre message de quelqu’un qui n’y a aucun paquet) part sans `to` vers toutes les sessions de l’utilisateur, et seule celle qui a un client MLS actif dans ce salon le traite. Les événements ne partent qu’aux participants du salon concernés, jamais à la guilde ni aux robots.

| Événement | Destinataires | Charge |
| --- | --- | --- |
| `VOICE_MLS_EXTERNAL_SENDER` | l’auteur d’un paquet de clés accepté | `signature_key`, `identity`, `ciphersuite` (1) |
| `VOICE_MLS_CREATE` | le fondateur désigné | `group_id` |
| `VOICE_MLS_PROPOSALS` | les membres du groupe à l’époque courante | `group_id`, `epoch`, `proposals` (liste de `MLSMessage`), `committer` (utilisateur désigné) |
| `VOICE_MLS_COMMIT` | les membres de l’époque précédente encore présents, engageur compris | `group_id`, `epoch` (nouvelle époque), `commit` |
| `VOICE_MLS_WELCOME` | chaque membre ajouté par ce Commit, seulement si le paquet ajouté est encore son paquet courant | `group_id`, `epoch`, `welcome`, `confirmation_tag` (étiquette de confirmation de la nouvelle époque, telle que le Commit accepté la porte) |
| `VOICE_MLS_REJECTED` | l’auteur d’un message refusé | `channel_id` (absent hors salon), `to` (absent dans les cas dits plus haut), `op` (17 à 21), `reason`, `expected_epoch` (époque courante du serveur, s’il y a un groupe, quand le refus porte sur un paquet de clés jugé par la salle, sur un Commit ou sur une fondation hors tour, absent sinon ; le client ne la lit que pour `stale_epoch`) |
| `VOICE_MLS_RESET` | les membres d’un groupe abandonné | aucune charge propre : le client jette son groupe et sa clé de session, puis publie un paquet neuf |

Motifs de refus (`reason`) : `unsupported` (salon de scène), `invalid` (message illisible ou invalide pour MLS ; pour l’opcode 20, signalement d’une époque inconnue, ou d’une époque passée hors de la fenêtre de 60 s, venu de l’engageur lui-même ou d’un utilisateur qui n’a reçu ni ce Commit ni ce Welcome), `rate_limited`, `not_in_voice`, `group_full`, `no_group` (aucun groupe ou aucun lot en attente), `stale_epoch` (le Commit ne s’appuie pas sur l’époque courante), `not_designated` (l’auteur n’a pas été désigné pour ce lot), `not_founder`, `unexpected_proposals` (le Commit ne couvre pas exactement le lot), `welcome_mismatch` (Welcome absent, en trop ou destiné à d’autres paquets), `unavailable` (la clé d’instance n’a pas pu être tirée).

## 4. Cycle de vie

### Arrivée

1. Après `POST /api/v1/voice/join`, le client charge le module WebAssembly MLS (à la demande, jamais au démarrage de l’interface), tire sa clé de session vocale et publie un paquet de clés (opcode 17).
2. Le serveur vérifie la signature, la suite, la durée de validité, que l’identité du paquet est l’utilisateur authentifié et que la clé de signature n’est pas déjà dans l’arbre, puis répond `VOICE_MLS_EXTERNAL_SENDER`. Il refuse aussi `invalid` tout paquet que les membres ne pourraient pas engager : capacités de la feuille sans la suite 0x0001, sans la version MLS 1.0 ou sans le type de justificatif `basic`, extension de feuille ou de paquet, validité hors des bornes ci-dessous, clé de chiffrement ou clé d’initialisation déjà portée par une feuille ou un nœud intérieur de l’arbre, ou par le paquet d’un autre participant, ou sur laquelle un chiffrement HPKE échoue (point X25519 d’ordre faible, longueur fausse : le serveur fait le même essai de chiffrement que l’engageur et les membres).
3. Validité d’un paquet, jugée à l’heure du serveur : elle commence au moins 30 min plus tôt (`KEY_PACKAGE_CLOCK_MARGIN`), finit au moins 30 jours plus tard (`KEY_PACKAGE_MIN_REMAINING`) et ne dure pas plus de 814 jours et une heure (`KEY_PACKAGE_MAX_VALIDITY`, le maximum que la RFC 9420, section 7.2, demande à l’application de fixer). Le client publie la validité ordinaire d’`openmls`, d’une heure avant à 84 jours après l’émission, élargie de 365 jours de chaque côté (`KEY_PACKAGE_CLOCK_TOLERANCE`), soit exactement ce maximum : deux horloges qui diffèrent de moins d’un an n’empêchent ni d’entrer ni d’engager. La feuille du fondateur suit les mêmes règles. Un membre juge pourtant la validité d’un paquet ajouté à sa propre heure (section 6) : s’il la trouve fausse, il refuse la proposition `Add`, publie un paquet neuf et ne signale rien. Entre clients à jour, il faut pour cela plus d’un an d’écart ; avec un paquet venu d’un autre client, voir la section 8.
4. Sans groupe, le serveur désigne le fondateur et lui envoie `VOICE_MLS_CREATE`. Le fondateur crée le groupe avec ce `group_id`, l’extension `external_senders` et sa propre feuille, puis renvoie GroupInfo et arbre (opcode 19). Le serveur vérifie `group_id`, époque 0, suite, une seule feuille à l’identité du fondateur, aucune extension de contexte autre que l’expéditeur externe et une feuille qui répond aux mêmes règles qu’un paquet de clés (clé de chiffrement sur laquelle un chiffrement HPKE réussit comprise), puis ouvre son `PublicGroup`. Un fondateur muet pendant 5 s, parti, ou qui publie un paquet neuf au lieu de fonder est remplacé par le suivant de l’ordre de passage, avec un `group_id` neuf.
5. Avec un groupe, l’arrivant entre dans le lot suivant par une proposition `Add` du serveur.

### Lots et désignation

- Le serveur compare l’arbre au salon : toute feuille dont le propriétaire est parti, ou dont la clé de signature n’est plus la clé de session courante de son propriétaire, doit partir (`Remove`) ; tout participant dont le paquet courant n’est pas dans l’arbre doit entrer (`Add`).
- Il émet ces propositions en un lot par époque, signées par la clé d’instance, dans cet ordre : retraits par feuille croissante, ajouts par ancienneté de présence. Le lot est immuable : un changement survenu après son envoi attend l’époque suivante.
- Fondateur et engageur sortent du même **ordre de passage**. Chaque compte présent a un rang, son arrivée ou son dernier recul : le rang le plus ancien passe d’abord et, à rang égal, le plus ancien dans le salon (heure d’entrée, puis identifiant). Un compte qui recule reste dans l’ordre : personne n’en est jamais retiré. Le rang suit le compte, pas la session, et disparaît quand le compte quitte le salon.
- Fait reculer un compte ce que le serveur constate lui-même : un délai de 5 s manqué par un engageur ou un fondateur, un engageur dont le Commit, même accepté, arrive 1,5 s ou plus après sa désignation (il ne retarde donc qu’un départ, puis passe derrière les autres), un fondateur qui publie un paquet neuf au lieu de fonder, un engageur qui en publie un au lieu d’engager alors qu’il a lui-même ouvert l’époque, un Commit inutilisable (voir « Commit »). Jusqu’au prochain Commit accepté, ce compte passe de plus après tous les autres. Les signalements peuvent aussi faire reculer (voir « Signalements »).
- L’engageur est le premier de cet ordre parmi les membres dont la feuille reste dans l’arbre. Le lot part à tous les membres de l’époque avec `committer`. Sans Commit accepté dans les 5 s, le suivant est désigné et le lot est renvoyé avec le nouveau `committer`. Un désigné qui quitte le salon ou publie un paquet neuf est remplacé aussitôt.
- Quand chaque membre a été désigné une fois sans résultat, le groupe est abandonné : `VOICE_MLS_RESET` aux membres, puis nouvelle fondation par le premier de l’ordre. Il l’est aussi quand le prochain à désigner est mis en cause par deux participants alors qu’un autre participant, sans échec ni mise en cause, attend hors du groupe : celui-ci fonde un groupe neuf, qui ajoute les autres.
- Si chaque désigné a refusé le lot en publiant un paquet neuf, les arrivants de ce lot peuvent fonder à leur tour, une fois. Celui qui ne fonde pas dans les 5 s est écarté (`invalid`) et republie 15 s plus tard ; pendant une minute (`FOUNDING_RETRY`), il l’est de nouveau aussitôt que tous refusent un lot qui l’ajoute.

### Commit

- Le désigné valide chaque proposition (voir section 6), engage le lot entier (`Commit`, avec un chemin de mise à jour si le lot retire quelqu’un, Welcome s’il en ajoute) et l’envoie (opcode 18) sans l’appliquer.
- Le serveur n’accepte que le premier Commit valide de l’époque : il doit venir d’un membre désigné pour ce lot (le désigné courant, ou un précédent qui n’a pas été mis en cause entre-temps), s’appuyer sur l’époque courante, porter exactement les propositions du lot par référence, rien d’autre, et le Welcome doit viser exactement les paquets ajoutés. Le serveur l’applique d’abord à une copie de son `PublicGroup` et essaie un chiffrement HPKE vers chaque clé publique que le Commit fait entrer dans l’arbre (feuille de l’engageur et nœuds de son chemin de mise à jour). Si l’un échoue, si deux de ces clés sont égales, si l’une est déjà portée par l’arbre ou par le paquet d’un participant, ou si la feuille de l’engageur ne répond pas aux règles d’un paquet de clés (capacités, aucune extension, 256 octets au plus), le Commit est refusé `invalid`, son auteur recule (la preuve est publique) et le suivant est désigné. Accepté, il est appliqué au `PublicGroup` : l’époque avance.
- Le serveur diffuse `VOICE_MLS_COMMIT` aux membres de l’époque précédente encore présents, puis `VOICE_MLS_WELCOME` aux seuls ajoutés, puis calcule le lot de l’époque suivante.
- Tout autre Commit de la même époque, arrivé après, est refusé (`stale_epoch`, `expected_epoch` = nouvelle époque). Le perdant jette son Commit en attente et applique celui qui a été diffusé. Aucune bifurcation d’époque n’est possible : le serveur est le seul à ordonner.
- L’engageur n’applique son Commit qu’en le recevant dans `VOICE_MLS_COMMIT` (comparaison octet par octet) ; un refus de ce Commit le lui fait jeter (section 6).

### Signalements

Le serveur ne voit ni les secrets de chemin chiffrés ni le contenu des Welcomes : un engageur hostile peut lui faire accepter un Commit que les membres ne peuvent pas appliquer (étiquette d’appartenance ou de confirmation fausse, secret de chemin absent, illisible ou sans rapport avec les clés publiques du chemin) ou un Welcome que l’arrivant ne peut pas ouvrir.

Un échec de lecture d’un Commit ou d’un Welcome accepté par le serveur est signalé quand seul son engageur peut l’avoir causé, et le membre republie seulement quand l’échec tient à son propre état ou à son horloge. Tout ce qu’un tiers pourrait causer dans un tel message est refusé par le serveur avant sa diffusion.

- Un membre qui reconnaît l’une de ces causes dans l’échec d’un Commit, ou un arrivant dont le Welcome ne s’ouvre pas, ou dont le groupe ouvert n’a pas le `group_id`, l’époque ou l’étiquette de confirmation `confirmation_tag` de l’événement, ou ne lui donne pas les clés privées de sa place dans l’arbre, envoie l’opcode 20 avec le `group_id` et l’époque de l’événement, puis republie un paquet. Un échec qui tient à son propre état (époque, lot, clé locale, validité d’un paquet jugée par son horloge) le fait seulement republier, sans signalement.
- Tant qu’un arrivant n’a appliqué aucun Commit depuis son Welcome, un désaccord entre son groupe et ce que relaie le serveur (lot qui ne s’applique pas à son groupe, Commit qu’il ne peut pas construire pour un lot, Commit de sa main refusé `invalid`) est attribué à l’engageur qui l’a accueilli : il le signale avec l’époque de l’accueil, puis republie. Les causes locales (liste des présents, horloge, stockage) restent sans signalement, et après un premier Commit appliqué ces désaccords redeviennent locaux.
- Le serveur garde, pour les 32 derniers Commits acceptés de la salle, l’engageur et les destinataires (membres de l’époque précédente encore présents et arrivants qui ont reçu un Welcome). Un signalement ne compte que s’il vient d’un destinataire autre que l’engageur, dans les 60 s qui suivent l’acceptation (`REPORT_WINDOW`) ou tant que ce Commit a ouvert l’époque courante ; sinon refus `invalid`. Répété, il ne reçoit aucune réponse et n’ajoute pas de mise en cause.
- Un signalement retenu met l’engageur en cause au nom de ce signaleur. Un membre est **mis en cause pour un lot** quand un arrivant de ce lot l’a signalé, ou quand deux participants l’ont signalé (`DEMOTION_REPORTERS`), sauf si tous les participants sont dans ce second cas. Il passe alors, pour ce lot, après ceux qui ne sont pas mis en cause ; un lot qui attendait son Commit est aussitôt confié au suivant. Un signaleur isolé ne peut donc que se faire réadmettre par un autre membre : les lots des autres ne changent pas d’engageur.
- Dès que deux signaleurs comptent contre lui, chaque signalement retenu fait aussi reculer l’engageur dans l’ordre de passage, même si le premier signaleur est parti depuis.
- Une mise en cause disparaît quand le compte visé quitte le salon. Quand son auteur s’en va, elle ne compte plus pour désigner ; elle n’est gardée que pour le recul de la ligne précédente. Une fois partis ceux qui ont signalé à tort, il ne reste donc que les rangs et les échecs constatés.
- Chaque compte ne compte que pour deux mises en cause (`REPORTER_ACCUSATIONS`), et deux signaleurs au plus comptent contre un même engageur ; une mise en cause répétée, ou contre un engageur que deux comptes ont déjà mis en cause, ne coûte rien. Au-delà, ses signalements orientent encore la désignation des lots qui l’ajoutent, mais ne font plus reculer personne. Ce crédit suit le compte, pas la session : ni une reconnexion ni le départ du signaleur ne le rendent, seul le départ du compte mis en cause le fait. Deux comptes qui s’entendent font donc reculer au plus deux membres honnêtes.
- Le serveur n’apprend par un signalement que le fait qu’un destinataire n’a pas pu traiter l’événement : aucun secret n’est transmis.

### Retour de l’accord

- Une fois partis les participants qui gênaient l’accord, tous ceux dont le module est en marche et qui répondent en moins de 5 s partagent de nouveau une époque en un temps borné par le nombre de présents, n, quel que soit le passé du salon : au plus 85 + 18 × (n − 1) secondes. Un participant honnête qui ne répond plus coûte au plus un délai par lot.
- Cette borne est mesurée, pas démontrée : `crates/rcord-mls/src/recovery.rs` rejoue des salons entiers (vraie salle, vrais clients MLS, horloge simulée, arrivées, départs, pannes et horloges fausses tirés d’une graine fixe) et vérifie qu’après le départ des fautifs tous les capables ont le même secret, dans ce délai, et que le groupe ne compte aucun absent.
- Ce que la salle retient pour désigner ne porte que sur les comptes présents : un rang et un échec chacun, et P × (P + 1) mises en cause au plus pour P présents. S’y ajoutent les 32 derniers Commits et, pendant une minute au plus après leur départ, les arrivants que tous avaient refusés. Du groupe, le serveur ne garde que l’époque courante et le lot en attente.

### Départ

- Départ, déconnexion, expulsion, déplacement, suspension de la place (droits illisibles, `voice.md`), fin d’appel, perte de `CONNECT` ou de `VIEW_CHANNEL`, session révoquée : la feuille du partant est retirée au lot suivant. Le serveur compare chaque salle MLS aux états vocaux à chaque message MLS reçu et, sinon, une fois par seconde : un départ compte donc avant le premier message traité après lui, et entre dans un lot au plus tard une seconde après avoir été enregistré, ou dans le lot suivant quand un lot attend déjà son Commit. Un retrait force toujours une nouvelle époque, même quand il ne reste qu’un membre, qui engage alors seul son lot. Jusqu’à cette époque, le partant reste dans la liste des membres du groupe, que chaque client peut comparer aux états vocaux.
- Quand plus aucun membre du groupe n’est présent, le groupe est abandonné et le salon refondé par le premier de l’ordre de passage parmi ceux qui ont publié un paquet ; quand le salon se vide, sa salle MLS disparaît.
- Le même utilisateur qui revient (F5, nouvelle connexion vocale, reprise après coupure, déplacement puis retour) publie une nouvelle clé de session : son ancienne feuille part et sa nouvelle entre, dans le même lot quand c’est possible.

### Époque et authentificateur

- Après chaque Commit appliqué ou Welcome, le module expose à l’interface le numéro d’époque, l’authentificateur d’époque (32 octets, `epoch_authenticator` de la RFC) et la liste des identités du groupe. Tous les membres d’une même époque ont le même authentificateur ; il change à chaque époque. Les secrets (secret d’époque, exportateur, clés privées) restent dans le module WebAssembly : aucune fonction de la liaison ne les rend.
- Le code de l’appel (6 blocs de 5 chiffres) est calculé sur l’appareil à partir de l’authentificateur (section 15).

## 5. Cas de concurrence

| Cas | Traitement |
| --- | --- |
| Deux Commits pour la même époque (désigné lent puis remplacé, les deux finissent) | le premier reçu est retenu et diffusé ; le second est refusé `stale_epoch` avec la nouvelle époque ; son auteur jette son Commit et applique le gagnant |
| Refus d’un Commit doublé, reçu alors que son auteur prépare déjà l’époque suivante | ce refus annonce l’époque où l’auteur se trouve déjà : il l’ignore et garde son Commit en attente |
| Proposition émise pendant qu’un Commit est en vol | impossible : un lot par époque, immuable ; le changement attend l’époque suivante, dont le lot est émis après acceptation du Commit |
| Désigné qui part avant de valider | le suivant est désigné aussitôt pour le même lot ; le départ du premier part au lot suivant |
| Arrivée puis départ avant l’engagement | l’arrivant est ajouté par le lot déjà émis, puis retiré au lot suivant ; aucun Welcome ne lui est envoyé s’il n’est plus là |
| Seul membre qui part pendant qu’un ajout attend | plus aucun membre : groupe abandonné, l’arrivant refonde un groupe neuf |
| Nouveau paquet du même utilisateur pendant qu’un lot l’ajoute avec l’ancien | l’ancien paquet entre, puis sort au lot suivant au profit du nouveau ; le Welcome de l’ancien n’est pas envoyé |
| Événement en retard ou rejoué après une reprise | ignoré : `group_id` différent, ou époque déjà passée |
| Client en retard (Commit d’une époque future, lot d’une époque future) ou en échec local | le client jette sa session et republie un paquet neuf ; le serveur le traite comme un retour |
| Commit ou Welcome que le destinataire ne peut pas traiter par la faute de l’engageur | le destinataire qui reconnaît cette faute envoie l’opcode 20, puis republie ; un membre qu’il n’a pas mis en cause l’ajoute de nouveau, et deux signaleurs font reculer l’engageur (section 4, « Signalements ») |
| Arrivant en désaccord avec le serveur avant d’avoir appliqué un Commit depuis son Welcome | au premier désaccord (lot inapplicable, Commit impossible à construire, Commit de sa main refusé `invalid`), il signale l’engageur qui l’a accueilli, puis republie |
| Trame MLS d’une autre session du même compte que celle qui tient la place vocale | ignorée, sans réponse ; elle ne compte pas dans le débit du compte |
| Lot qui croise l’annonce d’une entrée ou d’un départ | l’hôte ne compte présente qu’une place dont l’entrée a été annoncée (`VOICE_STATE_UPDATE`) et qui existe encore ; ces annonces et les événements MLS partent sous le même verrou, donc chaque membre les reçoit dans le même ordre. Aucun `Add` ne vise une personne pas encore annoncée ou déjà annoncée partie. Un paquet envoyé d’une place pas encore annoncée est refusé `not_in_voice` ; la réponse de `POST /voice/join` suit l’annonce, donc un client qui l’attend n’est jamais dans ce cas |
| Annonce d’entrée dépassée par un départ ou un déplacement | elle n’est pas envoyée ; un départ annoncé après l’entrée suivante du même compte est suivi, sans rien entre les deux, de l’annonce de sa place actuelle |
| Deux trames traitées l’une après l’autre par l’hôte | lecture des présents, traitement et envoi des événements de la salle se font sous le verrou des salles : ces événements partent dans l’ordre du traitement, et un arrivant entré entre les deux trames est vu par la seconde. Un refus prononcé sans que la salle ait traité la trame (débit dépassé, trame illisible, place absente ou pas encore annoncée, salon de conférence, service indisponible, aucun groupe) part directement vers la connexion qui l’a envoyée : il peut devancer un événement plus ancien de la salle |
| Fondateur qui ne répond pas | remplacé après 5 s avec un `group_id` neuf ; un GroupInfo tardif de l’ancien fondateur est refusé `not_founder` |
| Personne ne parvient à engager | après une désignation de chaque membre, `VOICE_MLS_RESET` puis refondation, d’abord par quelqu’un qui n’a pas échoué |

## 6. Ce que le client vérifie

- Une proposition vient de l’expéditeur externe d’index 0 (signature vérifiée par `openmls`), n’est qu’un `Add` ou un `Remove`, et porte l’époque courante.
- Un `Add` ne vise qu’un participant que le client voit dans le même salon vocal, et jamais une identité qui garderait une autre feuille dans l’arbre après le lot (pas d’identité en double).
- Un Commit reçu ne porte que les propositions du lot reçu, par référence ; un Welcome n’est accepté que si le groupe a la bonne suite, le `group_id`, l’époque et l’étiquette de confirmation annoncés par le serveur, l’expéditeur externe annoncé, des identités sans doublon, et s’il donne à l’arrivant les clés privées de sa place dans l’arbre. La durée de validité des feuilles déjà dans l’arbre n’est pas contrôlée à l’entrée par Welcome (`skip_lifetime_validation` d’`openmls`) : une feuille entrée par paquet de clés garde la validité de ce paquet tant que son membre n’a pas engagé, et un membre resté plus longtemps que cette validité bloquerait sinon chaque arrivant ; la validité des paquets ajoutés reste contrôlée par le serveur, l’engageur et chaque membre.
- Un refus local fait jeter la session et republier un paquet neuf ; s’il vient d’un Commit ou d’un Welcome que l’engageur a rendu inutilisable, l’opcode 20 part avant le nouveau paquet. Un refus de l’opcode 20 ne change rien à l’état du client.
- Le client garde un budget de 9 paquets de clés, rendu d’un paquet toutes les 10 s et commun à toutes ses connexions vocales (le serveur en accepte 10 d’avance, au même rythme) : budget épuisé, il garde son ancien moteur, suspend l’envoi et attend le prochain paquet permis. Six coupures en 12 s ne l’épuisent pas. Un refus `rate_limited` d’un paquet de clés est retenté 10 s plus tard, `invalid` ou `unavailable` 15 s plus tard ; `unsupported`, `group_full` et `not_in_voice` arrêtent le client jusqu’à la prochaine connexion vocale.
- Un module qui s’arrête (erreur WebAssembly) envoie l’opcode 21 puis se recharge 15 s plus tard, trois fois au plus par connexion vocale. Un accord qui n’avance pas pendant 20 s est repris du début avec un paquet neuf.
- Un refus `stale_epoch` dont `expected_epoch` est l’époque où se trouve déjà le client vise un Commit plus ancien, doublé par celui qui a ouvert cette époque : le client l’ignore. Tout autre refus `stale_epoch`, et un refus `not_designated` ou `rate_limited` d’un Commit, fait jeter le Commit en attente sans quitter l’époque ; les refus restants font republier un paquet neuf.

## 7. Ce que le serveur voit

| Le serveur voit | Le serveur ne voit jamais |
| --- | --- |
| les paquets de clés (clés publiques HPKE et de signature, identité) | les clés privées de session ou HPKE |
| les propositions, qu’il signe lui-même | le secret d’époque, le secret d’exportation, les secrets de chemin |
| les Commits en clair : expéditeur, propositions, clés publiques du chemin, secrets de chemin chiffrés pour chaque sous-arbre | les secrets de chemin déchiffrés |
| les Welcomes : secrets de groupe chiffrés pour chaque nouveau paquet, GroupInfo chiffré | le contenu de ces chiffrés |
| le GroupInfo de l’époque 0 et l’arbre public, l’époque, l’authentificateur n’est pas transmis | |
| les métadonnées : qui est dans quel salon, quand, combien de temps | |

Le test `e2e_j62a_voice_mls::no_message_seen_by_the_server_carries_an_epoch_secret` relève tous les octets MLS échangés avec le gateway pendant un scénario à trois et vérifie qu’aucun secret exporté d’aucune époque n’y figure.

## 8. Limites connues

- Le serveur reste maître de la liste des participants (SO-012, limite connue, suivi hors dépôt) : il peut faire entrer quelqu’un dans le groupe. Ce qui a changé en J62c : l’appareil montre qui détient les clés d’après le groupe lui-même, signale une présence absente du salon ou en double, et donne un code et des empreintes à comparer (section 15). Rien n’empêche l’ajout ; il se voit si les participants regardent et comparent.
- La clé d’instance change à chaque redémarrage du serveur ; les groupes, qui vivent en mémoire comme les états vocaux, sont refondés après un redémarrage.
- Un client hors groupe (robot, module arrêté) ne bloque pas les autres : dans un appel chiffré ils s’entendent sans lui, il n’entend rien et n’est pas entendu, et chacun le lit dans l’interface (section 13).
- Participants malveillants : le serveur ne peut pas départager un engageur et un unique signaleur (section 4). Tant qu’ils restent dans le salon, ils peuvent retarder l’accord de clés ou tenir d’autres participants à l’écart ; après leur départ, l’accord revient dans le délai de la section 4 (SO-011, limite de sécurité connue, et SO-073, défaut de sécurité corrigé pour les clients à jour, suivis hors dépôt). Leur présence n’ouvre rien à un tiers : aucun message de l’accord, même relayé par un membre, n’ouvre une époque à une personne qui n’en est pas membre (`every_message_relayed_by_a_member_opens_no_epoch_to_somebody_outside_it`) ; un membre peut en revanche toujours transmettre lui-même ce qu’il reçoit.
- `READY` donne les places du registre, pas les places annoncées : un client qui se connecte pendant une entrée peut voir la personne un instant avant son annonce. L’annonce suit toujours, et aucun lot ne vise cette personne avant elle.
- L’accord suppose des réponses en moins de 5 s : un salon dont tous les participants répondent plus lentement peut rester sans époque commune.
- Horloges : un client antérieur à l’élargissement des validités publie un paquet qui ne commence qu’une heure avant son émission. Le serveur le refuse si l’horloge de ce client avance de plus de 30 min ; un membre dont l’horloge retarde de plus d’une heure sur celle de ce client refuse de l’ajouter. De même, un paquet posé à la marge du serveur (30 min) est refusé par un membre qui retarde davantage. Ce membre republie sans signaler, et son tour d’engager passe au suivant.
- Un client d’une version antérieure ne signale pas tous les échecs que seul l’engageur peut causer : il republie sans signaler, et un engageur fautif peut alors le tenir à l’écart tant qu’il reste dans le salon ; l’accord revient après son départ. Les clients à jour signalent ces cas.

## 9. Interface

- Le module (`src/lib/mls/rcord_mls_wasm_bg.wasm`, sa liaison `rcord_mls_wasm.js` et leurs empreintes SHA-256 dans `rcord-mls.sha256`) est chargé à la connexion vocale seulement, sous la CSP existante (`'wasm-unsafe-eval'` depuis J60) : récupéré par `fetch`, compilé par `WebAssembly.compile`, instancié par `initSync`.
- Construction : `tools/scripts/build-mls-wasm.sh` (profil Cargo `wasm-mls`, `SOURCE_DATE_EPOCH=0`, chemins réécrits, `wasm-bindgen` sans section de nom ni de producteurs, liaison passée par `esbuild` sans commentaires). Le script exige rustc 1.99.1, `wasm-bindgen-cli` 0.2.130 et l’`esbuild` 0.25.12 de l’interface, les versions avec lesquelles l’empreinte enregistrée a été obtenue. Deux constructions à partir d’un dossier de construction vide ont donné les mêmes octets sur la même machine Windows ; l’identité entre machines ou systèmes n’a pas été mesurée.
- La CI vérifie les empreintes (`sha256sum -c`, test `the_committed_module_and_glue_match_their_recorded_fingerprints` de `rcord-mls-wasm`) et fait tourner l’automate du client contre le module versionné (`tests/j62a.test.ts`).
- Mode développeur seulement : l’onglet Connexion du dock vocal montre l’état de synchronisation (chargement, fondation, en attente d’accueil, synchronisé, validation en cours, resynchronisation, indisponible), l’époque, le nombre de membres, le début de l’authentificateur et, dans un appel chiffré, le compte des trames envoyées, retenues, déchiffrées et jetées. Un membre seul dans le groupe alors que d’autres personnes sont dans le salon lit « en attente des autres participants… », jamais « synchronisé ».

## 10. Trames chiffrées (version 1)

### Clé d’envoi

- Clé de 16 octets par feuille et par époque : `MLS-Exporter("rcord dave v1", numéro de feuille sur 4 octets gros-boutistes, 16)`. Deux feuilles, deux époques ou deux connexions du même compte (donc deux feuilles) n’ont jamais la même clé.
- Chiffrement AES-128-GCM par `crypto.subtle`, étiquette de 8 octets. Le nonce de 12 octets vaut 8 octets nuls suivis du compteur sur 4 octets gros-boutistes.
- Le compteur est commun à tous les médias et à toutes les époques d’une connexion vocale. Il part de 0, ne recule jamais et n’est jamais réutilisé ; à 4 096 trames de sa fin, l’envoi s’arrête et la connexion vocale est refaite.
- Les clés sont calculées dans le module WebAssembly, remises une seule fois au Worker de l’appel, importées non exportables, puis les octets copiés pour ce passage sont effacés. Le groupe MLS lui-même reste dans la mémoire de la page pendant l’appel. Une époque oubliée pendant son importation n’est pas gardée.

### Forme d’une trame

```
corps | étiquette (8) | compteur (5) | époque (2) | feuille (1) | plages (6 × n) | taille (1) | 0xE2 0xEE
```

- `corps` : la trame encodée, dont les plages claires restent lisibles et dont tout le reste est chiffré d’un seul tenant, dans l’ordre.
- `compteur`, `époque` (14 bits de poids faible), `feuille` et `plages` sont écrits en groupes de 7 bits, gros-boutistes, bit de poids fort à 1 : aucun de ces octets ne peut former un code de début H.264.
- Chaque plage claire est un écart depuis la fin de la précédente (4 octets) et une longueur (2 octets), 18 au plus.
- `taille` : `0x80 |` longueur du suffixe, de l’étiquette au marqueur (19 octets sans plage claire).
- Données authentifiées : `[1, média]`, puis les octets du compteur aux plages, puis les octets clairs du corps. `média` vaut 1 pour la voix (chuchotement compris), 2 pour le son d’un partage, 3 pour la caméra, 4 pour l’écran : une trame ne peut pas être présentée comme celle d’un autre média, et un octet clair modifié fait refuser la trame.

### Octets laissés en clair

Le relais a besoin de reconnaître une image clé, et le navigateur de découper la trame en paquets. Rien d’autre ne reste lisible.

| Codec | En clair |
| --- | --- |
| Opus | rien |
| VP8 | 1 octet d’une image ordinaire, 10 octets d’une image clé (marque et dimensions) |
| VP9 | 1 octet |
| H.264 | codes de début, unités SPS et PPS entières, en-tête de chaque tranche jusqu’à `pic_parameter_set_id` ; les unités d’un autre type (texte libre compris) sont retirées, les partitions de données sont refusées |

Un chiffré H.264 qui ferait apparaître un faux code de début est refait avec le compteur suivant, dix fois au plus, puis la trame est retenue. AV1 et H.265 ne sont pas proposés dans un appel chiffré : leur découpage n’a pas été relu. L’interface n’envoie aujourd’hui que H.264 et VP8 ; quand le navigateur ne nomme pas le codec d’une trame (Firefox, Safari avant 26), un code de début H.264 fait la différence.

### Réception

Une trame vide (le navigateur en envoie quelques-unes à l’ouverture d’une liaison) est ignorée. Une trame est jetée et comptée quand : elle n’a pas de suffixe valide (`clear`), aucune clé gardée ne correspond à son époque et à sa feuille (`unknown`), la feuille n’est pas celle de la personne à qui le serveur attribue le flux (`foreign`), son compteur a déjà été vu ou sort de la fenêtre de 2 048 (`replayed`), ou le déchiffrement échoue (`broken`). Une trame jetée n’est jamais jouée. Une image jetée fait demander une image clé, une fois par seconde au plus.

## 11. Droit d’envoyer

Rien ne sort sans une autorisation que le Worker applique lui-même. Quand elle porte une échéance (membre absent du salon, gateway perdu), une page gelée ne la prolonge pas ; l’autorisation ordinaire d’une époque synchronisée n’en porte pas et dure jusqu’à ce que la page la retire. Il n’existe aucun chemin de retour vers l’envoi en clair pendant un appel chiffré.

- Une époque n’autorise l’envoi que si le serveur l’a confirmée, par un `VOICE_MLS_WELCOME` ou un `VOICE_MLS_COMMIT` appliqué. Un groupe que le client vient de fonder n’ouvre rien.
- Toute sortie de l’état synchronisé (refus, réinitialisation, module arrêté, budget épuisé) retire l’autorisation avant toute autre action.
- Une époque neuve sert 500 ms après son application, le temps que les autres l’appliquent aussi ; les clés de l’ancienne servent encore 5 s à la lecture.
- Un membre du groupe absent du salon, ou la perte du gateway, laisse 2 s d’envoi sur l’époque en cours, puis suspend l’envoi jusqu’à l’époque suivante.
- Seul dans le groupe, rien n’est envoyé.
- Émetteurs et récepteurs reçoivent leur transformation (`RTCRtpScriptTransform`) avant toute négociation ; un émetteur que rien ne décrit au Worker n’envoie rien.
- La page interroge le Worker toutes les 5 s. Trois demandes de suite sans réponse, soit 20 s environ, valent un arrêt : l’écran quitte « Chiffré (expérimental) » et le chiffrement est relancé avec un nouveau Worker et de nouvelles clés. Pendant ce délai, un Worker arrêté n’envoie rien, mais l’écran ne le dit pas encore. Ce sont les demandes qui sont comptées, pas le temps passé : une page gelée ou une machine en veille ne compte pas comme un arrêt.

## 12. Ce que le serveur applique

- `channels.voice_encrypted` et `dm_channels.call_encrypted` (migration `0072`) disent le choix du prochain appel. L’état d’un appel est fixé par la première personne qui y entre et ne change plus jusqu’à ce que la dernière personne en sorte ; un robot resté seul ne le retient pas, et sa place prend l’état de l’appel suivant ; `VoiceStateEvent.encrypted` le porte.
- `POST /voice/join` avec `encrypts_media: true` déclare que l’appareil sait chiffrer. Sans cette déclaration, l’entrée dans un appel chiffré est refusée (`40162`), de même qu’un déplacement par un modérateur ; au-delà de 64 personnes, `40163`. Le serveur ne peut pas vérifier la déclaration : un client qui ment n’entend et ne montre rien.
- Le relais SFU jette et compte toute trame sans suffixe dans un appel chiffré, d’où qu’elle vienne. Le relais WebSocket fait de même (section 14). Les paquets d’un robot sont jetés, et `VOICE_SERVER_UPDATE.encrypted` le lui dit.
- Demandes d’images clés, appel chiffré ou non : pour chaque spectateur, diffuseur et source, 8 d’avance puis une toutes les 5 s.
- Un salon de conférence ne se chiffre pas (`400`).

## 13. Ce que voit la personne, et limites

- Avant d’entrer : bouclier et texte dans la liste des salons, l’en-tête d’une conversation et la bannière d’un appel entrant. Pendant l’appel : une ligne permanente au-dessus des commandes, « Appel non chiffré », « Sécurisation de l’appel… », « Chiffré (expérimental) » ou « Appel non sécurisé : rien n’est envoyé ». Le vert n’apparaît que pendant l’envoi, et seulement quand le code de l’appel est affichable : pendant une bascule de clé ou un départ, un sablier le remplace alors que le son et l’image partent encore, chiffrés avec la clé précédente.
- Après 5 s sans envoi alors que d’autres personnes sont là : « La sécurisation de l’appel a échoué. Votre son et votre image ne sont pas envoyés. Nouvel essai en cours. », puis l’annonce du retour.
- Une personne restée hors de l’accord est nommée après 5 s, avec ce qu’il faut faire.
- Un client qui attendait un appel chiffré et reçoit une réponse « non chiffré » quitte l’appel avant d’avoir ouvert une liaison. Déplacé par un modérateur d’un appel chiffré vers un salon qui ne l’est pas, il coupe micro, caméra et partage et le dit.
- Un participant peut écrire une trame au nom d’un autre membre de l’appel, puisque tous connaissent toutes les clés d’envoi, ou donner la clé à quelqu’un.
- Le chuchotement utilise les mêmes clés que le reste de l’appel : c’est le serveur qui choisit à qui il le remet. Le serveur seul ne peut pas l’écouter ; un serveur modifié qui le remettrait à un autre participant le lui ferait entendre, sans que personne ne le voie.
- Un serveur modifié peut encore ajouter un participant : il est visible dans la liste de ceux qui détiennent les clés (section 15), mais rcord ne vérifie pas son identité à la place des personnes. L’état affiché avant l’entrée est celui que le serveur annonce ; l’appareil ne le contredit que pour un salon qu’il a déjà vu chiffré (section 16).
- Le serveur voit toujours qui parle, quand, combien de temps, la taille et le rythme des trames, et les octets clairs du tableau ci-dessus. Le niveau sonore que le navigateur joint à chaque paquet audio (`ssrc-audio-level`) n’est plus envoyé dans un appel chiffré : l’extension est retirée de toute description reçue avant `setRemoteDescription`, pour le SFU comme en pair-à-pair. Une étiquette de 8 octets laisse à un faussaire une chance sur 2^64 par trame.
- Sans serveur vocal (P2P), la voix va d’un appareil à l’autre ; la caméra, l’écran et son son passent par le relais WebSocket, chiffrés (section 14).
- Ce que chaque fonction du vocal laisse au serveur ou à un tiers est dressé en section 17.
- Un navigateur sans `RTCRtpScriptTransform` est refusé : il faut Chrome ou Edge 141, Firefox 117 ou Safari 15.4 au moins. Seul Chrome a été essayé.
- Clips et replay vocal travaillent sur l’appareil, après déchiffrement ou avant chiffrement : ce qu’une personne enregistre n’est plus protégé par l’appel.

## 14. Relais WebSocket (J62c)

Le relais de secours (`voice.md`, « Repli par WebSocket ») porte dans un appel chiffré ce qu’il porte en clair : voix, caméra, écran et son d’écran. L’en-tête binaire ne change pas ; la charge est une trame de la section 10, avec les mêmes clés.

- Un seul point de passage côté client : `RelayVeil` (`src/lib/relay/veil.ts`). Chaque paquet encodé part au Worker de l’appel (ordre `seal`), qui applique le droit d’envoyer de la section 11, prend le compteur commun et rend la trame. Sans clé, sans autorisation ou sans Worker, il n’y a rien à envoyer ; la session ne garde aucun chemin de rechange en clair.
- Le compteur est le même que celui du SFU et du pair-à-pair : un appareil qui passe du SFU au relais puis revient ne réutilise jamais un couple (clé, compteur).
- Les trames gardent leur ordre. Une trame retenue au milieu d’une vidéo fait attendre l’image clé suivante, à l’envoi comme à la réception ; 64 trames au plus attendent le Worker par média, les suivantes sont abandonnées. Une trame dont le chiffrement ou la lecture échoue est perdue seule.
- Le serveur ne relaie que les trames marquées, d’un appel chiffré vers le même appel, et ne lit que l’en-tête : chaque paquet de voix y compte pour 20 ms, faute de pouvoir lire la durée Opus. À la réception, l’appareil décide lui-même si une image est une image clé, d’après l’octet VP8 authentifié, jamais d’après le drapeau de l’en-tête. Un relais ouvert pour un appel en clair ne sert jamais un appel chiffré, ni l’inverse. Les paquets d’un robot sont jetés. Ce relais ne s’ouvre qu’à un compte assis dans le salon, avec une session de personne : le jeton d’un robot, même assis, est refusé, et un appareil qui n’a pas déclaré savoir chiffrer n’obtient pas de place.
- Limites : le type du média est authentifié par la trame, mais l’horodatage de l’en-tête ne l’est pas ; un serveur modifié peut décaler le son et l’image, retarder ou jeter une trame, sans pouvoir la lire ni la changer.

Mesure du 27 décembre 2026, Chrome, trois comptes sur la même machine, SFU rendu injoignable : sur 8 arrivées et 8 départs, aucun trou de son entre les personnes présentes, chiffré comme en clair (seuil : 100 ms). La personne qui arrive entend les autres après 687 à 708 ms chiffré, contre 50 à 63 ms en clair : c’est le temps de l’accord de clés. Aucune annonce de transition n’est donc ajoutée ; le protocole DAVE de Discord en a une (`PREPARE_TRANSITION`, `EXECUTE_TRANSITION`).

## 15. Code de l’appel et détenteurs des clés (J62c)

Onglet « Confidentialité » de la connexion vocale, ouvert aussi par « Vérifier » sur la ligne de sécurité de l’appel.

- **Code de l’appel** : 6 blocs de 5 chiffres, `SHA-256("rcord call code 1" ‖ authentificateur d’époque)`, lu par groupes de 5 octets gros-boutistes modulo 100 000. Il est le même pour tous les membres d’une époque, quel que soit le chemin (SFU, pair-à-pair, relais), et change à chaque arrivée et à chaque départ.
- **Empreinte d’un participant** : même forme, `SHA-256("rcord call print 1" ‖ identifiant du compte sur 8 octets gros-boutistes ‖ clé publique de signature de sa feuille)`. Elle vaut pour une entrée dans l’appel, pas pour un appareil ni pour une personne : la clé est tirée à chaque connexion vocale et peut l’être de nouveau pendant l’appel quand l’accord est repris.
- **Détenteurs** : la liste vient de l’arbre du groupe MLS que l’appareil utilise, jamais de la liste du serveur. Une présence du groupe absente du salon et un compte présent deux fois sont signalés, dans la liste et sur la ligne de l’appel. Deux comptes au même nom affiché le sont aussi, car les noms viennent du serveur ; la comparaison ignore la casse et les caractères invisibles, et la liste retire des noms les caractères qui changent le sens d’écriture. Deux noms écrits avec des lettres d’alphabets différents mais semblables ne sont pas reconnus : le nom de compte est affiché à côté.
- Le code et les empreintes ne sont montrés que si l’envoi est ouvert, sans échéance, sur la dernière époque reçue. Ils disparaissent pendant une bascule de clé, un départ, une coupure du gateway, une reprise de l’accord ou un échec. Un compte présent deux fois retire le vert de la ligne de l’appel et de l’onglet, qui passent à l’alerte ; le code et les empreintes restent lisibles pour comparer. Aucune marque « vérifié » n’existe ni ne passe d’un appel à l’autre. Un code copié puis retiré ou changé est signalé comme périmé tant que l’onglet reste ouvert ; il reste dans le presse-papiers.
- Ce que la comparaison montre : des appareils qui lisent le même code partagent la même époque, donc les mêmes clés et la même liste. Ce qu’elle ne montre pas : qui est derrière un nom, un appareil piraté, une personne qui enregistre, une application modifiée par le serveur qui la distribue. Elle doit se faire hors de rcord : un serveur qui transmet le code peut le changer.
- Une personne ajoutée par un serveur modifié et annoncée dans le salon se présente comme toute arrivée : une ligne de plus dans la liste, sous le nom que donne le serveur, et un code qui change. L’appareil ne peut pas la distinguer d’une arrivée normale, et le code reste le même chez tous : il faut savoir qui est attendu, compter les présences de la liste et comparer les empreintes hors de rcord. L’onglet, la fin de la lecture bloc par bloc et le guide le disent.
- Les chiffres sont courts pour être lus : 30 chiffres portent moins d’information que l’authentificateur.

## 16. Salons déjà vus chiffrés (J62c)

- L’appareil retient, par compte et dans le stockage local (`rcord.sealed.v1:<compte>`), les salons et conversations où il est entré chiffré (200 au plus) et ceux qu’il a vus annoncés chiffrés (200 au plus, liste à part : une longue liste d’annonces ne chasse pas un salon où la personne est entrée).
- Si un tel salon est annoncé non chiffré, une question s’affiche avant toute demande au serveur : ni micro, ni place, ni sonnerie. « Ne pas entrer » est le choix par défaut. Entrer efface ce salon de la mémoire dès que le serveur a accepté l’entrée ; une entrée refusée la garde. Une reprise automatique, un déplacement par un modérateur ou un salon temporaire donné par le serveur ne posent pas la question : l’entrée est refusée et la raison est écrite.
- Un appel garde l’état de son début. Si le réglage passe à « Chiffré » pendant un appel non chiffré, l’appareil qui y est déjà assis reste dans cet appel, reprise de liaison comprise. Toute autre entrée pose la question, qui dit alors que l’appel en cours a pu commencer avant le réglage.
- Changer soi-même le réglage vers « Non chiffré » efface le salon de la mémoire de cet appareil.
- Limites : la première entrée dépend toujours de ce que le serveur annonce ; la mémoire est effacée à la déconnexion du compte, avec les autres données locales ; elle ne passe pas d’un appareil à l’autre ; un stockage refusé par le navigateur ne retient rien ; un salon jamais affiché sur cet appareil n’est pas connu, et un salon supprimé puis recréé sous le même nom est un salon nouveau.

## 17. Ce que chaque fonction du vocal laisse voir

Dans un appel « Chiffré (expérimental) ». « Présence » veut dire : qui est là, depuis quand, micro coupé, partage en cours.

| Fonction | Ce que le serveur voit ou peut faire | Un tiers | Dans l’interface |
| --- | --- | --- | --- |
| Voix, caméra, écran, son d’écran | présence, taille et rythme des trames, octets clairs de la section 10 ; pas le contenu | un serveur TURN voit la même chose et les adresses | « Chiffré (expérimental) » |
| Qui parle | début et fin de chaque prise de parole, envoyés par le client (`VOICE_SPEAKING`) | non | onglet « Confidentialité » |
| Niveau sonore de chaque paquet | rien depuis J62c ; le rythme et la taille des paquets restent visibles | non | aucune mention |
| Chuchotement | à qui, et quand ; choisit à qui la voix est remise | non | section 13 |
| Table de sons, sons d’entrée | quel son, par qui, quand ; garde les fichiers et demande à chaque appareil de les jouer | non | onglet « Confidentialité » |
| Tableau blanc | tout le contenu, gardé en mémoire | non | onglet « Confidentialité » |
| Visionnage commun | l’adresse de la vidéo, la position, les commandes | le site de la vidéo voit chaque appareil | onglet « Confidentialité » |
| Jeux et activités intégrés | tout l’état de la partie et ses résultats | non | onglet « Confidentialité » |
| Applications embarquées | session et participants transmis à l’application | l’application voit le pseudo, l’avatar et l’adresse de chacun | onglet « Confidentialité » |
| Clips et Replay | les accords donnés ; le fichier seulement si la personne le publie, comme toute pièce jointe | non | accords dans le même onglet |
| Aperçu miniature d’un écran | coupé : ni envoyé, ni accepté | non | dit sur la carte d’aperçu et dans l’onglet « Confidentialité » |
| Robots, musique comprise | présence ; coupés : rien n’est entendu ni diffusé | le robot ne reçoit que des trames qu’il ne peut pas lire | dit sur la ligne de l’appel et dans l’onglet « Confidentialité » |
| Réduction de bruit | rien : elle tourne sur l’appareil, avant le chiffrement | non | aucune mention |
| Sonnerie, invitations, statut du salon | qui appelle qui, quand, et le texte du statut | non | aucune mention |
| Qualité et codecs demandés | résolution, débit et codec de chaque partage | non | aucune mention |
| Salon de conférence | ne se chiffre pas : le serveur entend et voit tout | non | le réglage n’y est pas proposé |
