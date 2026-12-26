# Chiffrement de bout en bout de la voix : groupe MLS d’un salon vocal

Ce document est la référence du chiffrement de bout en bout de la voix et de la vidéo de rcord. Il décrit l’accord de clés de groupe livré en J62a : tous les participants d’un salon vocal ou d’un appel privé partagent un groupe MLS (RFC 9420) à jour, dont le secret de chaque époque n’est jamais connu du serveur. Le média n’est pas encore chiffré par ces clés ; le chiffrement des trames, le relais WebSocket chiffré, les transitions sans coupure, la politique par salon et la vérification visible ne sont pas encore livrés. Tant que le média n’est pas chiffré, l’interface n’affiche aucun badge de chiffrement de bout en bout.

Code : `crates/rcord-mls` (logique de client et service de livraison, natif), `crates/rcord-mls-wasm` (liaison `wasm-bindgen` pour l’interface), `crates/rcord-proto/src/voice_mls.rs` (messages du gateway et bornes), `crates/rcord-server/src/gateway/voice_mls.rs` (salle MLS de chaque salon), `apps/desktop/ui/src/lib/voiceMlsDriver.ts` (automate du client de l’interface) et `apps/desktop/ui/src/lib/voiceMls.ts` (chargement du module et branchement au gateway).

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

Débit par compte : 6 paquets de clés par 60 s, 20 messages des opcodes 18, 19 et 20 par 10 s, partagés par toutes les sessions qui tiennent tour à tour la place vocale du compte ; au-delà, refus `rate_limited`. Ces trames comptent aussi dans le seau général du gateway. Les quatre opcodes sont réservés aux sessions humaines : une session de robot les ignore. Ils ne valent que pour la session qui tient la place vocale du compte : une trame d’une autre session du même compte est ignorée sans réponse et ne compte pas dans ce débit ; un compte qui n’est dans aucun salon vocal reçoit le refus `not_in_voice`, et ses trames comptent dans un seau à part, si bien qu’elles n’entament pas le débit de la place qu’il prendra.

### Du serveur vers le client

Chaque événement porte `channel_id` (le salon vocal ou le MP de l’appel) et `to`, la clé de signature publique de la session vocale destinataire : un onglet ou un appareil du même compte qui n’a pas publié cette clé ignore l’événement. Seules exceptions : un refus prononcé à l’admission d’une trame (débit, hors salon, trame illisible, clé d’instance indisponible, aucun groupe) part sans `to`, et sans `channel_id` quand l’auteur n’est dans aucun salon, vers la seule connexion qui a envoyé la trame ; un refus prononcé par une salle qui n’a pas de clé à nommer (paquet de clés illisible, autre message de quelqu’un qui n’y a aucun paquet) part sans `to` vers toutes les sessions de l’utilisateur, et seule celle qui a un client MLS actif dans ce salon le traite. Les événements ne partent qu’aux participants du salon concernés, jamais à la guilde ni aux robots.

| Événement | Destinataires | Charge |
| --- | --- | --- |
| `VOICE_MLS_EXTERNAL_SENDER` | l’auteur d’un paquet de clés accepté | `signature_key`, `identity`, `ciphersuite` (1) |
| `VOICE_MLS_CREATE` | le fondateur désigné | `group_id` |
| `VOICE_MLS_PROPOSALS` | les membres du groupe à l’époque courante | `group_id`, `epoch`, `proposals` (liste de `MLSMessage`), `committer` (utilisateur désigné) |
| `VOICE_MLS_COMMIT` | les membres de l’époque précédente encore présents, engageur compris | `group_id`, `epoch` (nouvelle époque), `commit` |
| `VOICE_MLS_WELCOME` | chaque membre ajouté par ce Commit, seulement si le paquet ajouté est encore son paquet courant | `group_id`, `epoch`, `welcome`, `confirmation_tag` (étiquette de confirmation de la nouvelle époque, telle que le Commit accepté la porte) |
| `VOICE_MLS_REJECTED` | l’auteur d’un message refusé | `channel_id` (absent hors salon), `to` (absent dans les cas dits plus haut), `op` (17, 18, 19 ou 20), `reason`, `expected_epoch` (époque courante du serveur, s’il y a un groupe, quand le refus porte sur un paquet de clés jugé par la salle, sur un Commit ou sur une fondation hors tour, absent sinon ; le client ne la lit que pour `stale_epoch`) |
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
- Fait reculer un compte ce que le serveur constate lui-même : un délai de 5 s manqué par un engageur ou un fondateur, un fondateur qui publie un paquet neuf au lieu de fonder, un engageur qui en publie un au lieu d’engager alors qu’il a lui-même ouvert l’époque, un Commit inutilisable (voir « Commit »). Jusqu’au prochain Commit accepté, ce compte passe de plus après tous les autres. Les signalements peuvent aussi faire reculer (voir « Signalements »).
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
- Le code de confidentialité lisible (6 blocs de 5 chiffres) dérivé de l’authentificateur et le badge ne sont pas encore livrés.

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
- Le client ne publie pas plus de 5 paquets de clés par 60 s (le serveur en accepte 6) : au-delà, il attend la fin de la fenêtre. Un refus `rate_limited`, `invalid` ou `unavailable` d’un paquet de clés est retenté 15 s plus tard ; `unsupported`, `group_full` et `not_in_voice` arrêtent le client jusqu’à la prochaine connexion vocale.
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

- Le serveur reste maître de la liste des participants (SO-012, défaut de sécurité connu, non corrigé, suivi hors dépôt). La parade est la comparaison des codes de confidentialité, pas encore livrée.
- La clé d’instance change à chaque redémarrage du serveur ; les groupes, qui vivent en mémoire comme les états vocaux, sont refondés après un redémarrage.
- Un client hors groupe (robot, ancien client, module refusé) ne bloque rien en J62a : le média n’est pas chiffré et aucune politique par salon n’existe encore.
- Participants malveillants : le serveur ne peut pas départager un engageur et un unique signaleur (section 4). Tant qu’ils restent dans le salon, ils peuvent retarder l’accord de clés ou tenir d’autres participants à l’écart ; après leur départ, l’accord revient dans le délai de la section 4 (SO-011, limite de sécurité connue, et SO-073, défaut de sécurité corrigé pour les clients à jour, suivis hors dépôt). Leur présence n’ouvre rien à un tiers : aucun message de l’accord, même relayé par un membre, n’ouvre une époque à une personne qui n’en est pas membre (`every_message_relayed_by_a_member_opens_no_epoch_to_somebody_outside_it`) ; un membre peut en revanche toujours transmettre lui-même ce qu’il reçoit.
- `READY` donne les places du registre, pas les places annoncées : un client qui se connecte pendant une entrée peut voir la personne un instant avant son annonce. L’annonce suit toujours, et aucun lot ne vise cette personne avant elle.
- L’accord suppose des réponses en moins de 5 s : un salon dont tous les participants répondent plus lentement peut rester sans époque commune.
- Horloges : un client antérieur à l’élargissement des validités publie un paquet qui ne commence qu’une heure avant son émission. Le serveur le refuse si l’horloge de ce client avance de plus de 30 min ; un membre dont l’horloge retarde de plus d’une heure sur celle de ce client refuse de l’ajouter. De même, un paquet posé à la marge du serveur (30 min) est refusé par un membre qui retarde davantage. Ce membre republie sans signaler, et son tour d’engager passe au suivant.
- Un client d’une version antérieure ne signale pas tous les échecs que seul l’engageur peut causer : il republie sans signaler, et un engageur fautif peut alors le tenir à l’écart tant qu’il reste dans le salon ; l’accord revient après son départ. Les clients à jour signalent ces cas.

## 9. Interface

- Le module (`src/lib/mls/rcord_mls_wasm_bg.wasm`, sa liaison `rcord_mls_wasm.js` et leurs empreintes SHA-256 dans `rcord-mls.sha256`) est chargé à la connexion vocale seulement, sous la CSP existante (`'wasm-unsafe-eval'` depuis J60) : récupéré par `fetch`, compilé par `WebAssembly.compile`, instancié par `initSync`.
- Construction : `tools/scripts/build-mls-wasm.sh` (profil Cargo `wasm-mls`, `SOURCE_DATE_EPOCH=0`, chemins réécrits, `wasm-bindgen` sans section de nom ni de producteurs, liaison passée par `esbuild` sans commentaires). Le script exige rustc 1.99.1, `wasm-bindgen-cli` 0.2.130 et l’`esbuild` 0.25.12 de l’interface, les versions avec lesquelles l’empreinte enregistrée a été obtenue. Deux constructions à partir d’un dossier de construction vide ont donné les mêmes octets sur la même machine Windows ; l’identité entre machines ou systèmes n’a pas été mesurée.
- La CI vérifie les empreintes (`sha256sum -c`, test `the_committed_module_and_glue_match_their_recorded_fingerprints` de `rcord-mls-wasm`) et fait tourner l’automate du client contre le module versionné (`tests/j62a.test.ts`).
- Mode développeur seulement : l’onglet Connexion du dock vocal montre l’état de synchronisation (chargement, fondation, en attente d’accueil, synchronisé, validation en cours, resynchronisation, indisponible), l’époque, le nombre de membres et le début de l’authentificateur.
