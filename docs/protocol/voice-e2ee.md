# Chiffrement de bout en bout de la voix : groupe MLS d’un salon vocal

Ce document est la référence du chiffrement de bout en bout de la voix et de la vidéo de rcord. Il décrit l’accord de clés de groupe livré en J62a : tous les participants d’un salon vocal ou d’un appel privé partagent un groupe MLS (RFC 9420) à jour, dont le secret de chaque époque n’est jamais connu du serveur. Le média n’est pas encore chiffré par ces clés ; le chiffrement des trames, le relais WebSocket chiffré, les transitions sans coupure, la politique par salon et la vérification visible ne sont pas encore livrés. Tant que le média n’est pas chiffré, l’interface n’affiche aucun badge de chiffrement de bout en bout.

Code : `crates/rcord-mls` (logique de client et service de livraison, natif), `crates/rcord-mls-wasm` (liaison `wasm-bindgen` pour l’interface), `crates/rcord-proto/src/voice_mls.rs` (messages du gateway et bornes), `crates/rcord-server/src/gateway/voice_mls.rs` (salle MLS de chaque salon), `apps/desktop/ui/src/lib/voiceMlsDriver.ts` (automate du client de l’interface) et `apps/desktop/ui/src/lib/voiceMls.ts` (chargement du module et branchement au gateway).

## 1. Rôles

| Rôle | Qui | Clé |
| --- | --- | --- |
| Membre | client vocal humain (navigateur ou application de bureau) dont le module MLS s’est chargé | clé de session vocale Ed25519 tirée dans le module WebAssembly à chaque connexion vocale, jamais exportée ; identité MLS = identifiant de l’utilisateur sur 8 octets gros-boutistes |
| Service de livraison et expéditeur externe | `rcord-server` | clé d’instance Ed25519 tirée au premier message MLS reçu par le serveur et gardée en mémoire seulement ; identité `rcord-voice-ds` ; seul expéditeur externe du groupe (index 0) |
| Engageur désigné | le membre présent dans le salon depuis le plus longtemps parmi ceux qui ont une feuille dans le groupe, hors membres écartés sur signalement (section 4) | sa clé de session vocale |
| Fondateur | le participant présent depuis le plus longtemps quand le salon n’a pas encore de groupe | sa clé de session vocale |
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

## 3. Messages du gateway

Tous les champs binaires sont en base64 standard (avec remplissage). Les bornes portent sur les octets décodés ; un champ trop long, mal encodé ou un message illisible est refusé.

### Du client vers le serveur

| Opcode | Nom | Charge | Borne |
| --- | --- | --- | --- |
| 17 | Voice MLS Key Package | `{ "key_package" }` : `MLSMessage` portant un `KeyPackage` signé par la clé de session vocale | 2 048 octets |
| 18 | Voice MLS Commit | `{ "epoch", "commit", "welcome"? }` : `epoch` est l’époque sur laquelle le Commit s’appuie ; `welcome` est obligatoire si le lot ajoute quelqu’un, interdit sinon | Commit 12 288 octets, Welcome 32 768 octets |
| 19 | Voice MLS Group Info | `{ "group_id", "group_info", "ratchet_tree" }` : réponse du fondateur, GroupInfo signé de l’époque 0 et arbre à une feuille | 4 096 octets chacun |
| 20 | Voice MLS Failure | `{ "group_id", "epoch" }` : signale que le Commit ou le Welcome qui a ouvert l’époque `epoch` de ce groupe n’a pas pu être traité (section 4, « Signalements ») | `group_id` de 16 octets exactement |

Débit par utilisateur : 6 paquets de clés par 60 s, 20 messages des opcodes 18, 19 et 20 par 10 s ; au-delà, refus `rate_limited`. Ces trames comptent aussi dans le seau général du gateway. Les quatre opcodes sont réservés aux sessions humaines : une session de robot les ignore. Ils ne valent que pour l’utilisateur inscrit dans un salon vocal (sinon refus `not_in_voice`).

### Du serveur vers le client

Chaque événement porte `channel_id` (le salon vocal ou le MP de l’appel) et `to`, la clé de signature publique de la session vocale destinataire : un onglet ou un appareil du même compte qui n’a pas publié cette clé ignore l’événement. Seule exception : un refus prononcé à l’admission d’une trame (débit, hors salon, trame illisible, clé d’instance indisponible, aucun groupe) part sans `to`, et sans `channel_id` quand l’auteur n’est dans aucun salon ; il vise toutes les sessions de l’utilisateur, et seule celle qui a un client MLS actif dans ce salon le traite. Les événements ne partent qu’aux participants du salon concernés, jamais à la guilde ni aux robots.

| Événement | Destinataires | Charge |
| --- | --- | --- |
| `VOICE_MLS_EXTERNAL_SENDER` | l’auteur d’un paquet de clés accepté | `signature_key`, `identity`, `ciphersuite` (1) |
| `VOICE_MLS_CREATE` | le fondateur désigné | `group_id` |
| `VOICE_MLS_PROPOSALS` | les membres du groupe à l’époque courante | `group_id`, `epoch`, `proposals` (liste de `MLSMessage`), `committer` (utilisateur désigné) |
| `VOICE_MLS_COMMIT` | les membres de l’époque précédente encore présents, engageur compris | `group_id`, `epoch` (nouvelle époque), `commit` |
| `VOICE_MLS_WELCOME` | chaque membre ajouté par ce Commit, seulement si le paquet ajouté est encore son paquet courant | `group_id`, `epoch`, `welcome`, `confirmation_tag` (étiquette de confirmation de la nouvelle époque, telle que le Commit accepté la porte) |
| `VOICE_MLS_REJECTED` | l’auteur d’un message refusé | `channel_id` (absent hors salon), `to` (absent pour un refus d’admission), `op` (17, 18, 19 ou 20), `reason`, `expected_epoch` (époque courante du serveur pour `stale_epoch`, absent sinon) |
| `VOICE_MLS_RESET` | les membres d’un groupe abandonné | aucune charge propre : le client jette son groupe et sa clé de session, puis publie un paquet neuf |

Motifs de refus (`reason`) : `unsupported` (salon de scène), `invalid` (message illisible ou invalide pour MLS ; pour l’opcode 20, signalement d’une époque inconnue, sortie de la fenêtre de 60 s, venu de l’engageur lui-même ou d’un utilisateur qui n’a reçu ni ce Commit ni ce Welcome), `rate_limited`, `not_in_voice`, `group_full`, `no_group` (aucun groupe ou aucun lot en attente), `stale_epoch` (le Commit ne s’appuie pas sur l’époque courante), `not_designated` (l’auteur n’a pas été désigné pour ce lot), `not_founder`, `unexpected_proposals` (le Commit ne couvre pas exactement le lot), `welcome_mismatch` (Welcome absent, en trop ou destiné à d’autres paquets), `unavailable` (la clé d’instance n’a pas pu être tirée).

## 4. Cycle de vie

### Arrivée

1. Après `POST /api/v1/voice/join`, le client charge le module WebAssembly MLS (à la demande, jamais au démarrage de l’interface), tire sa clé de session vocale et publie un paquet de clés (opcode 17).
2. Le serveur vérifie la signature, la suite, la durée de validité, que l’identité du paquet est l’utilisateur authentifié et que la clé de signature n’est pas déjà dans l’arbre, puis répond `VOICE_MLS_EXTERNAL_SENDER`. Il refuse aussi `invalid` tout paquet que les membres ne pourraient pas engager : capacités de la feuille sans la suite 0x0001, sans la version MLS 1.0 ou sans le type de justificatif `basic`, extension de feuille ou de paquet, validité qui finit dans moins de 30 jours (`KEY_PACKAGE_MIN_REMAINING`) ou qui commence moins de 30 min avant l’heure du serveur (`KEY_PACKAGE_CLOCK_MARGIN` : tout paquet admis est ainsi valide pour un membre dont l’horloge retarde jusqu’à 30 min sur celle du serveur ; un membre qui retarde davantage refuse la proposition `Add` de ce paquet, republie un paquet et ne signale rien), clé de chiffrement ou clé d’initialisation déjà portée par une feuille de l’arbre ou par le paquet d’un autre participant, ou sur laquelle un chiffrement HPKE échoue (point X25519 d’ordre faible, longueur fausse : le serveur fait le même essai de chiffrement que l’engageur et les membres). Un paquet d’`openmls` commence une heure avant son émission : un client dont l’horloge avance de plus de 30 min sur celle du serveur voit donc son paquet refusé.
3. Sans groupe, le serveur désigne le fondateur et lui envoie `VOICE_MLS_CREATE`. Le fondateur crée le groupe avec ce `group_id`, l’extension `external_senders` et sa propre feuille, puis renvoie GroupInfo et arbre (opcode 19). Le serveur vérifie `group_id`, époque 0, suite, une seule feuille à l’identité du fondateur, aucune extension de contexte autre que l’expéditeur externe et une feuille qui répond aux mêmes règles qu’un paquet de clés (clé de chiffrement sur laquelle un chiffrement HPKE réussit comprise), puis ouvre son `PublicGroup`. Un fondateur muet pendant 5 s, ou parti, est remplacé par le suivant, avec un `group_id` neuf.
4. Avec un groupe, l’arrivant entre dans le lot suivant par une proposition `Add` du serveur.

### Lots et désignation

- Le serveur compare l’arbre au salon : toute feuille dont le propriétaire est parti, ou dont la clé de signature n’est plus la clé de session courante de son propriétaire, doit partir (`Remove`) ; tout participant dont le paquet courant n’est pas dans l’arbre doit entrer (`Add`).
- Il émet ces propositions en un lot par époque, signées par la clé d’instance, dans cet ordre : retraits par feuille croissante, ajouts par ancienneté de présence. Le lot est immuable : un changement survenu après son envoi attend l’époque suivante.
- Il désigne l’engageur : le membre présent depuis le plus longtemps (heure d’entrée dans le salon, puis identifiant) parmi ceux dont la feuille reste dans l’arbre, en passant d’abord les membres écartés ou mis en cause pour ce lot (voir « Signalements »). Le lot part à tous les membres de l’époque avec `committer`.
- Sans Commit accepté dans les 5 s, le suivant dans l’ordre est désigné et le lot est renvoyé avec le nouveau `committer`. Un désigné qui quitte le salon est remplacé aussitôt. Quand chaque membre a été désigné une fois sans résultat, le groupe est abandonné : `VOICE_MLS_RESET` aux membres, puis nouvelle fondation. Si chaque désigné a republié un paquet (donc refusé le lot) et que le lot ajoutait quelqu’un, les paquets ajoutés par ce lot sont d’abord écartés (`invalid`) : leurs auteurs republient 15 s plus tard.

### Commit

- Le désigné valide chaque proposition (voir section 6), engage le lot entier (`Commit` avec chemin de mise à jour, Welcome si le lot ajoute quelqu’un) et l’envoie (opcode 18) sans l’appliquer.
- Le serveur n’accepte que le premier Commit valide de l’époque : il doit venir d’un membre désigné pour ce lot (le désigné courant, ou un précédent qui n’a pas été écarté ou mis en cause entre-temps), s’appuyer sur l’époque courante, porter exactement les propositions du lot par référence, rien d’autre, et le Welcome doit viser exactement les paquets ajoutés. Le serveur l’applique d’abord à une copie de son `PublicGroup` et essaie un chiffrement HPKE vers chaque clé publique que le Commit fait entrer dans l’arbre (feuille de l’engageur et nœuds de son chemin de mise à jour) : si l’un échoue, le Commit est refusé `invalid` et son auteur est écarté aussitôt (la preuve est publique). Accepté, il est appliqué au `PublicGroup` : l’époque avance.
- Le serveur diffuse `VOICE_MLS_COMMIT` aux membres de l’époque précédente encore présents, puis `VOICE_MLS_WELCOME` aux seuls ajoutés, puis calcule le lot de l’époque suivante.
- Tout autre Commit de la même époque, arrivé après, est refusé (`stale_epoch`, `expected_epoch` = nouvelle époque). Le perdant jette son Commit en attente et applique celui qui a été diffusé. Aucune bifurcation d’époque n’est possible : le serveur est le seul à ordonner.
- L’engageur n’applique son Commit qu’en le recevant dans `VOICE_MLS_COMMIT` (comparaison octet par octet) ; un refus lui fait jeter son Commit en attente.

### Signalements

Le serveur ne voit ni les secrets de chemin chiffrés ni le contenu des Welcomes : un engageur hostile peut lui faire accepter un Commit que les membres ne peuvent pas appliquer (étiquette d’appartenance ou de confirmation fausse, secret de chemin illisible ou sans rapport avec les clés publiques du chemin) ou un Welcome que l’arrivant ne peut pas ouvrir.

- Un membre qui échoue sur un Commit pour l’une de ces causes, ou un arrivant qui ne peut pas ouvrir son Welcome ou dont le groupe ouvert n’a pas l’étiquette de confirmation `confirmation_tag` de l’événement, envoie l’opcode 20 avec le `group_id` et l’époque de l’événement, puis republie un paquet. Un échec qui tient à son propre état (époque, lot, clé locale, validité d’un paquet jugée par son horloge) le fait seulement republier, sans signalement. L’étiquette de confirmation du Welcome empêche un arrivant d’ouvrir un Welcome cohérent mais étranger au Commit accepté, qui ferait accuser l’engageur suivant.
- Le serveur garde, pour les 32 derniers Commits acceptés de la salle, l’engageur et les destinataires (membres de l’époque précédente encore présents et arrivants qui ont reçu un Welcome). Un signalement ne compte que s’il vient d’un destinataire autre que l’engageur, dans les 60 s qui suivent l’acceptation (`REPORT_WINDOW`), une fois par destinataire et par Commit ; sinon refus `invalid` (un doublon est ignoré sans réponse).
- Un signalement retenu ajoute l’engageur aux mises en cause de ce signaleur, qui les garde toutes tant qu’il reste dans le salon : pour un lot qui ajoute ce signaleur, un membre qu’il n’a pas mis en cause est désigné avant ceux qu’il a mis en cause (le lot en attente est aussitôt confié au suivant) ; s’il les a tous mis en cause, l’ancienneté décide de nouveau. Les engageurs mis en cause restent désignés en premier pour les autres lots : un signaleur isolé ne peut que se faire réadmettre par un autre membre.
- Deux signaleurs distincts contre le même engageur (`EXCLUSION_REPORTERS`) l’écartent, même si le premier a quitté le salon depuis : il n’est plus jamais désigné ni engageur dans cette salle, tant qu’elle existe. Un écarté reste membre du groupe et du salon ; il n’est désigné qu’en dernier recours, quand tous les participants sont écartés, et même alors, pour un lot qui ajoute un signaleur, un membre que ce signaleur n’a pas mis en cause passe d’abord. Quand l’arbre ne compte plus que des écartés et qu’arrive un participant non écarté, ce participant refonde le groupe et y ajoute les autres.
- Chaque compte ne compte que pour deux mises en cause par salle (`REPORTER_ACCUSATIONS`), contre deux engageurs encore non écartés ; une mise en cause répétée du même engageur, ou d’un engageur déjà écarté, ne lui coûte rien. Au-delà, ses signalements orientent encore la désignation des lots qui l’ajoutent, mais n’écartent plus personne. Ce crédit suit le compte, pas la session : il ne revient ni après une reconnexion ni après un départ.
- Un seul membre hostile ne peut donc pas écarter un engageur honnête : il ne peut que le faire passer pour les lots qui l’ajoutent lui-même. Deux membres hostiles, les plus anciens, qui rendent tour à tour illisible le Welcome d’un arrivant, le font réadmettre par un troisième membre, et un second arrivant qu’ils visent de même les écarte tous les deux. Des comptes complices qui signalent à tort les Commits des membres honnêtes écartent au plus autant de membres qu’ils sont de comptes, puis plus personne ; tant qu’un membre honnête non écarté reste dans l’arbre, c’est lui qui admet un arrivant ou un membre qui revient (section 8 pour les autres cas).
- Le serveur n’apprend par un signalement que le fait qu’un destinataire n’a pas pu traiter l’événement : aucun secret n’est transmis.

### Départ

- Départ, déconnexion, expulsion, déplacement, fin d’appel, perte de `CONNECT` ou de `VIEW_CHANNEL`, session révoquée : la feuille du partant est retirée au lot suivant. Le serveur compare chaque salle MLS aux états vocaux à chaque message MLS reçu et, sinon, une fois par seconde : un départ entre dans un lot au plus tard une seconde après avoir été enregistré. Un retrait force toujours une nouvelle époque, même quand il ne reste qu’un membre, qui engage alors seul son lot.
- Quand plus aucun membre du groupe n’est présent, le groupe est abandonné et le salon refondé par le plus ancien participant qui a publié un paquet ; quand le salon se vide, sa salle MLS disparaît.
- Le même utilisateur qui revient (F5, nouvelle connexion vocale, reprise après coupure, déplacement puis retour) publie une nouvelle clé de session : son ancienne feuille part et sa nouvelle entre, dans le même lot quand c’est possible.

### Époque et authentificateur

- Après chaque Commit appliqué ou Welcome, le module expose à l’interface le numéro d’époque, l’authentificateur d’époque (32 octets, `epoch_authenticator` de la RFC) et la liste des identités du groupe. Tous les membres d’une même époque ont le même authentificateur ; il change à chaque époque. Les secrets (secret d’époque, exportateur, clés privées) restent dans le module WebAssembly : aucune fonction de la liaison ne les rend.
- Le code de confidentialité lisible (6 blocs de 5 chiffres) dérivé de l’authentificateur et le badge ne sont pas encore livrés.

## 5. Cas de concurrence

| Cas | Traitement |
| --- | --- |
| Deux Commits pour la même époque (désigné lent puis remplacé, les deux finissent) | le premier reçu est retenu et diffusé ; le second est refusé `stale_epoch` avec la nouvelle époque ; son auteur jette son Commit et applique le gagnant |
| Proposition émise pendant qu’un Commit est en vol | impossible : un lot par époque, immuable ; le changement attend l’époque suivante, dont le lot est émis après acceptation du Commit |
| Désigné qui part avant de valider | le suivant est désigné aussitôt pour le même lot ; le départ du premier part au lot suivant |
| Arrivée puis départ avant l’engagement | l’arrivant est ajouté par le lot déjà émis, puis retiré au lot suivant ; aucun Welcome ne lui est envoyé s’il n’est plus là |
| Seul membre qui part pendant qu’un ajout attend | plus aucun membre : groupe abandonné, l’arrivant refonde un groupe neuf |
| Nouveau paquet du même utilisateur pendant qu’un lot l’ajoute avec l’ancien | l’ancien paquet entre, puis sort au lot suivant au profit du nouveau ; le Welcome de l’ancien n’est pas envoyé |
| Événement en retard ou rejoué après une reprise | ignoré : `group_id` différent, ou époque déjà passée |
| Client en retard (Commit d’une époque future, lot d’une époque future) ou en échec local | le client jette sa session et republie un paquet neuf ; le serveur le traite comme un retour |
| Commit ou Welcome que le destinataire ne peut pas traiter par la faute de l’engageur | le destinataire envoie l’opcode 20, puis republie ; deux signaleurs écartent l’engageur (section 4, « Signalements ») |
| Fondateur qui ne répond pas | remplacé après 5 s avec un `group_id` neuf ; un GroupInfo tardif de l’ancien fondateur est refusé `not_founder` |
| Personne ne parvient à engager | après une désignation de chaque membre, `VOICE_MLS_RESET` puis refondation |

## 6. Ce que le client vérifie

- Une proposition vient de l’expéditeur externe d’index 0 (signature vérifiée par `openmls`), n’est qu’un `Add` ou un `Remove`, et porte l’époque courante.
- Un `Add` ne vise qu’un participant que le client voit dans le même salon vocal, et jamais une identité qui garderait une autre feuille dans l’arbre après le lot (pas d’identité en double).
- Un Commit reçu ne porte que les propositions du lot reçu, par référence ; un Welcome n’est accepté que si le groupe a la bonne suite, l’étiquette de confirmation annoncée par le serveur, l’expéditeur externe annoncé et des identités sans doublon. La durée de validité des feuilles déjà dans l’arbre n’est pas contrôlée à l’entrée par Welcome (`skip_lifetime_validation` d’`openmls`) : une feuille entrée par paquet de clés garde la validité de ce paquet tant que son membre n’a pas engagé, et un membre resté plus longtemps que cette validité bloquerait sinon chaque arrivant ; la validité des paquets ajoutés reste contrôlée par le serveur, l’engageur et chaque membre.
- Un refus local fait jeter la session et republier un paquet neuf ; s’il vient d’un Commit ou d’un Welcome que l’engageur a rendu inutilisable, l’opcode 20 part avant le nouveau paquet. Un refus de l’opcode 20 ne change rien à l’état du client.
- Le client ne publie pas plus de 5 paquets de clés par 60 s (le serveur en accepte 6) : au-delà, il attend la fin de la fenêtre. Un refus `rate_limited`, `invalid` ou `unavailable` d’un paquet de clés est retenté 15 s plus tard ; `unsupported`, `group_full` et `not_in_voice` arrêtent le client jusqu’à la prochaine connexion vocale.
- Un refus `stale_epoch`, `not_designated` ou `rate_limited` d’un Commit fait jeter le Commit en attente sans quitter l’époque ; tout autre refus fait republier un paquet neuf.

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

- Le serveur reste maître de la liste des participants : il pourrait ajouter un fantôme visible dans le salon. La parade est la comparaison des codes de confidentialité, pas encore livrée.
- La clé d’instance change à chaque redémarrage du serveur ; les groupes, qui vivent en mémoire comme les états vocaux, sont refondés après un redémarrage.
- Un client hors groupe (robot, ancien client, module refusé) ne bloque rien en J62a : le média n’est pas chiffré et aucune politique par salon n’existe encore.
- Engageur hostile et signalements (section 4) : le serveur ne peut pas départager un engageur et un unique signaleur. Dans un salon à deux, ou quand l’engageur hostile ne vise qu’un seul destinataire à la fois, ce destinataire est réadmis par un autre membre (ou reste dehors s’il n’y en a pas) et l’engageur garde la désignation pour les autres lots. À deux, chaque tentative coûte un paquet de clés à l’arrivant : la boucle s’arrête à la limite de 6 paquets par minute, et seul l’autre participant de l’appel en subit l’effet. Des comptes qui s’entendent peuvent écarter de la désignation des engageurs honnêtes, au plus un par compte complice (deux mises en cause comptées par compte) : ces engageurs restent membres du groupe. Tant qu’un membre honnête non écarté est dans l’arbre, il admet un arrivant qui a mis en cause les complices. Quand l’arbre ne compte plus, hors écartés, que les complices (seuls avec l’arrivant, ou après avoir écarté autant de membres honnêtes qu’ils sont de comptes), ils tiennent cet arrivant hors du groupe, dans la même boucle bornée, jusqu’à ce que les comptes qu’ils visent aient réuni deux mises en cause comptées contre chacun d’eux, ce qui demande au moins autant de comptes visés que de complices (un arrivant dépense d’abord son crédit sur les plus anciens) ; un arrivant non écarté refonde alors le groupe, et un membre écarté qui revient est d’abord confié à un écarté qu’il n’a pas mis en cause. Chaque compte complice nouveau n’apporte que deux mises en cause de plus. Les mises en cause, le crédit de chaque compte et les écartements vivent avec la salle MLS du salon, tant qu’un participant y reste, et disparaissent quand le salon se vide ; les mises en cause comptées sont bornées à deux par compte venu dans le salon.
- Un membre dont l’horloge retarde de plus de 30 min sur celle du serveur peut refuser la proposition `Add` d’un paquet admis ; il republie sans signaler, sans conséquence pour l’engageur.

## 9. Interface

- Le module (`src/lib/mls/rcord_mls_wasm_bg.wasm`, sa liaison `rcord_mls_wasm.js` et leurs empreintes SHA-256 dans `rcord-mls.sha256`) est chargé à la connexion vocale seulement, sous la CSP existante (`'wasm-unsafe-eval'` depuis J60) : récupéré par `fetch`, compilé par `WebAssembly.compile`, instancié par `initSync`.
- Construction : `tools/scripts/build-mls-wasm.sh` (profil Cargo `wasm-mls`, `SOURCE_DATE_EPOCH=0`, chemins réécrits, `wasm-bindgen` sans section de nom ni de producteurs, liaison passée par `esbuild` sans commentaires). Le script exige rustc 1.99.1, `wasm-bindgen-cli` 0.2.130 et l’`esbuild` 0.25.12 de l’interface, les versions avec lesquelles l’empreinte enregistrée a été obtenue. Deux constructions à partir d’un dossier de construction vide ont donné les mêmes octets sur la même machine Windows ; l’identité entre machines ou systèmes n’a pas été mesurée.
- La CI vérifie les empreintes (`sha256sum -c`, test `the_committed_module_and_glue_match_their_recorded_fingerprints` de `rcord-mls-wasm`) et fait tourner l’automate du client contre le module versionné (`tests/j62a.test.ts`).
- Mode développeur seulement : l’onglet Connexion du dock vocal montre l’état de synchronisation (chargement, fondation, en attente d’accueil, synchronisé, validation en cours, resynchronisation, indisponible), l’époque, le nombre de membres et le début de l’authentificateur.
