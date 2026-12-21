# Chiffrement de bout en bout de la voix : groupe MLS d’un salon vocal

Ce document est la référence du chiffrement de bout en bout de la voix et de la vidéo de rcord. Il décrit l’accord de clés de groupe livré en J62a : tous les participants d’un salon vocal ou d’un appel privé partagent un groupe MLS (RFC 9420) à jour, dont le secret de chaque époque n’est jamais connu du serveur. Le média n’est pas encore chiffré par ces clés ; le chiffrement des trames, le relais WebSocket chiffré, les transitions sans coupure, la politique par salon et la vérification visible ne sont pas encore livrés. Tant que le média n’est pas chiffré, l’interface n’affiche aucun badge de chiffrement de bout en bout.

Code : `crates/rcord-mls` (logique de client et service de livraison, natif), `crates/rcord-mls-wasm` (liaison `wasm-bindgen` pour l’interface), `crates/rcord-proto/src/voice_mls.rs` (messages du gateway et bornes), `crates/rcord-server/src/gateway/voice_mls.rs` (salle MLS de chaque salon), `apps/desktop/ui/src/lib/voiceMlsDriver.ts` (automate du client de l’interface) et `apps/desktop/ui/src/lib/voiceMls.ts` (chargement du module et branchement au gateway).

## 1. Rôles

| Rôle | Qui | Clé |
| --- | --- | --- |
| Membre | client vocal humain (navigateur ou application de bureau) dont le module MLS s’est chargé | clé de session vocale Ed25519 tirée dans le module WebAssembly à chaque connexion vocale, jamais exportée ; identité MLS = identifiant de l’utilisateur sur 8 octets gros-boutistes |
| Service de livraison et expéditeur externe | `rcord-server` | clé d’instance Ed25519 tirée au premier message MLS reçu par le serveur et gardée en mémoire seulement ; identité `rcord-voice-ds` ; seul expéditeur externe du groupe (index 0) |
| Engageur désigné | le membre présent dans le salon depuis le plus longtemps parmi ceux qui ont une feuille dans le groupe | sa clé de session vocale |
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

Débit par utilisateur : 6 paquets de clés par 60 s, 20 messages des opcodes 18 et 19 par 10 s ; au-delà, refus `rate_limited`. Ces trames comptent aussi dans le seau général du gateway. Les trois opcodes sont réservés aux sessions humaines : une session de robot les ignore. Ils ne valent que pour l’utilisateur inscrit dans un salon vocal (sinon refus `not_in_voice`).

### Du serveur vers le client

Chaque événement porte `channel_id` (le salon vocal ou le MP de l’appel) et `to`, la clé de signature publique de la session vocale destinataire : un onglet ou un appareil du même compte qui n’a pas publié cette clé ignore l’événement. Seule exception : un refus prononcé à l’admission d’une trame (débit, hors salon, trame illisible, clé d’instance indisponible, aucun groupe) part sans `to`, et sans `channel_id` quand l’auteur n’est dans aucun salon ; il vise toutes les sessions de l’utilisateur, et seule celle qui a un client MLS actif dans ce salon le traite. Les événements ne partent qu’aux participants du salon concernés, jamais à la guilde ni aux robots.

| Événement | Destinataires | Charge |
| --- | --- | --- |
| `VOICE_MLS_EXTERNAL_SENDER` | l’auteur d’un paquet de clés accepté | `signature_key`, `identity`, `ciphersuite` (1) |
| `VOICE_MLS_CREATE` | le fondateur désigné | `group_id` |
| `VOICE_MLS_PROPOSALS` | les membres du groupe à l’époque courante | `group_id`, `epoch`, `proposals` (liste de `MLSMessage`), `committer` (utilisateur désigné) |
| `VOICE_MLS_COMMIT` | les membres de l’époque précédente encore présents, engageur compris | `group_id`, `epoch` (nouvelle époque), `commit` |
| `VOICE_MLS_WELCOME` | chaque membre ajouté par ce Commit, seulement si le paquet ajouté est encore son paquet courant | `group_id`, `epoch`, `welcome` |
| `VOICE_MLS_REJECTED` | l’auteur d’un message refusé | `channel_id` (absent hors salon), `to` (absent pour un refus d’admission), `op` (17, 18 ou 19), `reason`, `expected_epoch` (époque courante du serveur pour `stale_epoch`, absent sinon) |
| `VOICE_MLS_RESET` | les membres d’un groupe abandonné | aucune charge propre : le client jette son groupe et sa clé de session, puis publie un paquet neuf |

Motifs de refus (`reason`) : `unsupported` (salon de scène), `invalid` (message illisible ou invalide pour MLS), `rate_limited`, `not_in_voice`, `group_full`, `no_group` (aucun groupe ou aucun lot en attente), `stale_epoch` (le Commit ne s’appuie pas sur l’époque courante), `not_designated` (l’auteur n’a pas été désigné pour ce lot), `not_founder`, `unexpected_proposals` (le Commit ne couvre pas exactement le lot), `welcome_mismatch` (Welcome absent, en trop ou destiné à d’autres paquets), `unavailable` (la clé d’instance n’a pas pu être tirée).

## 4. Cycle de vie

### Arrivée

1. Après `POST /api/v1/voice/join`, le client charge le module WebAssembly MLS (à la demande, jamais au démarrage de l’interface), tire sa clé de session vocale et publie un paquet de clés (opcode 17).
2. Le serveur vérifie la signature, la suite, la durée de validité, que l’identité du paquet est l’utilisateur authentifié et que la clé de signature n’est pas déjà dans l’arbre, puis répond `VOICE_MLS_EXTERNAL_SENDER`. Il refuse aussi `invalid` tout paquet que les membres ne pourraient pas engager : capacités de la feuille sans la suite 0x0001, sans la version MLS 1.0 ou sans le type de justificatif `basic`, extension de feuille ou de paquet, validité qui finit dans moins de 30 jours (`KEY_PACKAGE_MIN_REMAINING`) ou qui commence moins de 5 min avant l’heure du serveur (`KEY_PACKAGE_CLOCK_MARGIN` : un membre dont l’horloge retarde refuserait sinon la proposition), clé de chiffrement ou clé d’initialisation déjà portée par une feuille de l’arbre ou par le paquet d’un autre participant, ou sur laquelle un chiffrement HPKE échoue (point X25519 d’ordre faible, longueur fausse : le serveur fait le même essai de chiffrement que l’engageur et les membres). Un client dont l’horloge avance de plus de 55 min sur celle du serveur voit donc son paquet refusé.
3. Sans groupe, le serveur désigne le fondateur et lui envoie `VOICE_MLS_CREATE`. Le fondateur crée le groupe avec ce `group_id`, l’extension `external_senders` et sa propre feuille, puis renvoie GroupInfo et arbre (opcode 19). Le serveur vérifie `group_id`, époque 0, suite, une seule feuille à l’identité du fondateur, aucune extension de contexte autre que l’expéditeur externe et une feuille qui répond aux mêmes règles qu’un paquet de clés, puis ouvre son `PublicGroup`. Un fondateur muet pendant 5 s, ou parti, est remplacé par le suivant, avec un `group_id` neuf.
4. Avec un groupe, l’arrivant entre dans le lot suivant par une proposition `Add` du serveur.

### Lots et désignation

- Le serveur compare l’arbre au salon : toute feuille dont le propriétaire est parti, ou dont la clé de signature n’est plus la clé de session courante de son propriétaire, doit partir (`Remove`) ; tout participant dont le paquet courant n’est pas dans l’arbre doit entrer (`Add`).
- Il émet ces propositions en un lot par époque, signées par la clé d’instance, dans cet ordre : retraits par feuille croissante, ajouts par ancienneté de présence. Le lot est immuable : un changement survenu après son envoi attend l’époque suivante.
- Il désigne l’engageur : le membre présent depuis le plus longtemps (heure d’entrée dans le salon, puis identifiant) parmi ceux dont la feuille reste dans l’arbre. Le lot part à tous les membres de l’époque avec `committer`.
- Sans Commit accepté dans les 5 s, le suivant dans l’ordre est désigné et le lot est renvoyé avec le nouveau `committer`. Un désigné qui quitte le salon est remplacé aussitôt. Quand chaque membre a été désigné une fois sans résultat, le groupe est abandonné : `VOICE_MLS_RESET` aux membres, puis nouvelle fondation. Si chaque désigné a republié un paquet (donc refusé le lot) et que le lot ajoutait quelqu’un, les paquets ajoutés par ce lot sont d’abord écartés (`invalid`) : leurs auteurs republient 15 s plus tard.

### Commit

- Le désigné valide chaque proposition (voir section 6), engage le lot entier (`Commit` avec chemin de mise à jour, Welcome si le lot ajoute quelqu’un) et l’envoie (opcode 18) sans l’appliquer.
- Le serveur n’accepte que le premier Commit valide de l’époque : il doit venir d’un membre désigné pour ce lot (le désigné courant ou un précédent), s’appuyer sur l’époque courante, porter exactement les propositions du lot par référence, rien d’autre, et le Welcome doit viser exactement les paquets ajoutés. Accepté, il est appliqué au `PublicGroup` : l’époque avance.
- Le serveur diffuse `VOICE_MLS_COMMIT` aux membres de l’époque précédente encore présents, puis `VOICE_MLS_WELCOME` aux seuls ajoutés, puis calcule le lot de l’époque suivante.
- Tout autre Commit de la même époque, arrivé après, est refusé (`stale_epoch`, `expected_epoch` = nouvelle époque). Le perdant jette son Commit en attente et applique celui qui a été diffusé. Aucune bifurcation d’époque n’est possible : le serveur est le seul à ordonner.
- L’engageur n’applique son Commit qu’en le recevant dans `VOICE_MLS_COMMIT` (comparaison octet par octet) ; un refus lui fait jeter son Commit en attente.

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
| Client en retard (Commit d’une époque future, lot d’une époque future, Welcome ou Commit illisible) | le client jette sa session et republie un paquet neuf ; le serveur le traite comme un retour |
| Fondateur qui ne répond pas | remplacé après 5 s avec un `group_id` neuf ; un GroupInfo tardif de l’ancien fondateur est refusé `not_founder` |
| Personne ne parvient à engager | après une désignation de chaque membre, `VOICE_MLS_RESET` puis refondation |

## 6. Ce que le client vérifie

- Une proposition vient de l’expéditeur externe d’index 0 (signature vérifiée par `openmls`), n’est qu’un `Add` ou un `Remove`, et porte l’époque courante.
- Un `Add` ne vise qu’un participant que le client voit dans le même salon vocal, et jamais une identité qui garderait une autre feuille dans l’arbre après le lot (pas d’identité en double).
- Un Commit reçu ne porte que les propositions du lot reçu, par référence ; un Welcome n’est accepté que si le groupe a la bonne suite, l’expéditeur externe annoncé et des identités sans doublon. La durée de validité des feuilles déjà dans l’arbre n’est pas contrôlée à l’entrée par Welcome (`skip_lifetime_validation` d’`openmls`) : une feuille entrée par paquet de clés garde la validité de ce paquet tant que son membre n’a pas engagé, et un membre resté plus longtemps que cette validité bloquerait sinon chaque arrivant ; la validité des paquets ajoutés reste contrôlée par le serveur, l’engageur et chaque membre.
- Un refus local fait jeter la session et republier un paquet neuf.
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
- Un engageur désigné hostile peut envoyer un Welcome ou des secrets de chemin chiffrés illisibles : le serveur ne voit pas ces chiffrés et accepte le Commit, l’arrivant ou les membres touchés républient un paquet, et le même membre, toujours le plus ancien, reste désigné en premier au lot suivant. Le groupe ne se stabilise pas tant qu’il reste dans le salon ; seule son exclusion du salon y met fin. Le même membre, désigné ou fondateur, peut aussi placer dans l’arbre une clé de chiffrement inutilisable (feuille ou nœud du chemin de mise à jour, feuille du fondateur) : le serveur ne l’essaie pas encore, et chaque Commit suivant qui doit chiffrer vers elle échoue.

## 9. Interface

- Le module (`src/lib/mls/rcord_mls_wasm_bg.wasm`, sa liaison `rcord_mls_wasm.js` et leurs empreintes SHA-256 dans `rcord-mls.sha256`) est chargé à la connexion vocale seulement, sous la CSP existante (`'wasm-unsafe-eval'` depuis J60) : récupéré par `fetch`, compilé par `WebAssembly.compile`, instancié par `initSync`.
- Construction : `tools/scripts/build-mls-wasm.sh` (profil Cargo `wasm-mls`, `SOURCE_DATE_EPOCH=0`, chemins réécrits, `wasm-bindgen` sans section de nom ni de producteurs, liaison passée par `esbuild` sans commentaires). Le script exige rustc 1.99.1, `wasm-bindgen-cli` 0.2.130 et l’`esbuild` 0.25.12 de l’interface, les versions avec lesquelles l’empreinte enregistrée a été obtenue. Deux constructions à partir d’un dossier de construction vide ont donné les mêmes octets sur la même machine Windows ; l’identité entre machines ou systèmes n’a pas été mesurée.
- La CI vérifie les empreintes (`sha256sum -c`, test `the_committed_module_and_glue_match_their_recorded_fingerprints` de `rcord-mls-wasm`) et fait tourner l’automate du client contre le module versionné (`tests/j62a.test.ts`).
- Mode développeur seulement : l’onglet Connexion du dock vocal montre l’état de synchronisation (chargement, fondation, en attente d’accueil, synchronisé, validation en cours, resynchronisation, indisponible), l’époque, le nombre de membres et le début de l’authentificateur.
