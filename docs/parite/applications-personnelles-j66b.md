# Applications personnelles — fiche de parité (J66b)

Fonction : une personne installe une application pour elle-même et s'en sert partout où elle peut écrire, sans que le robot de l'application soit membre du serveur.

## Sources consultées

Lues le 31 décembre 2026 :

- `docs.discord.com/developers/resources/application` : contextes d'installation (`GUILD_INSTALL`, `USER_INSTALL`), réglage par défaut, visibilité des commandes personnelles.
- `docs.discord.com/developers/interactions/application-commands` : `integration_types`, `contexts`, valeurs par défaut.
- `docs.discord.com/developers/interactions/receiving-and-responding` : contexte reçu, limite de cinq suites, durée du jeton, `app_permissions`.
- `docs.discord.com/developers/topics/permissions` : `USE_EXTERNAL_APPS`.
- `docs.discord.com/developers/tutorials/developing-a-user-installable-app` : exemple officiel.

Non lues en entier : les articles de support « Moderating Apps on Discord », « Using Apps on Discord » et « How to Discover and Add Apps » refusent la lecture automatique (403). Quelques lignes viennent des extraits donnés par le moteur de recherche ; elles sont marquées « extrait ». Une ligne marquée « non sourcé » décrit l'usage connu de Discord sans page officielle lue pour la confirmer.

## Installation

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 1.1 | Une application déclare où elle s'installe : serveur, personne, ou les deux ; serveur seul au départ | Réglage « Installations possibles » du portail, `integration_types` de l'application, serveur seul au départ | identique |
| 1.2 | L'installation personnelle ne demande aucune permission de serveur | Même règle | identique |
| 1.3 | Choix « Ajouter à mes applications » ou « Ajouter à un serveur » à l'ouverture du lien (extrait) | Même choix sur la carte de l'application, dans Découvrir et sur le lien d'installation | identique |
| 1.4 | Lien OAuth 2.0 avec la portée `applications.commands` seule | Même portée, sur l'écran d'accord de rcord | identique |
| 1.5 | L'écran d'accord liste ce que l'application pourra faire | Il dit ce qui est installé, ce que l'application recevra et ce qu'elle ne recevra jamais | adapté à rcord : texte plus précis, vie privée |
| 1.6 | Désinstallation dans Paramètres, Applications autorisées (non sourcé) | Liste « Applications personnelles » dans Paramètres, Connexions, à part des sites autorisés | adapté à rcord : deux accords différents, deux listes |
| 1.7 | Aucune limite publiée | 50 applications par personne | adapté à rcord : petits serveurs |
| 1.8 | Nombre approximatif de personnes qui ont installé l'application, montré à son auteur | Rien n'est montré à l'auteur | adapté à rcord : vie privée |
| 1.9 | Paramètres d'installation par défaut par contexte (`integration_types_config`) | Une installation personnelle n'a ni permission ni portée à régler | adapté à rcord |

## Commandes

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 2.1 | `integration_types` par commande globale, par défaut ceux de l'application | Même champ, même défaut | identique |
| 2.2 | `contexts` : `GUILD`, `BOT_DM`, `PRIVATE_CHANNEL` | `guild`, `bot_dm`, `private_channel` | identique |
| 2.3 | `PRIVATE_CHANNEL` demande `USER_INSTALL` | Même refus | identique |
| 2.4 | `contexts` absent : tous les contextes | `guild` seulement, comme depuis le SDK 0.2 | adapté à rcord : une commande déjà publiée ne s'ouvre pas d'elle-même aux conversations |
| 2.5 | `BOT_DM` ouvert à toute application | Réservé au robot officiel de l'instance | adapté à rcord : règle de J51d-1, un robot n'ouvre pas de conversation avec une personne |
| 2.6 | Commandes d'une application personnelle visibles de son installateur seulement | Même règle | identique |
| 2.7 | Dans le menu `/`, les applications récentes sont en haut (extrait) | « Récentes » : les trois dernières commandes d'applications choisies, en haut quand on tape `/` seul | adapté à rcord : gardées sur l'appareil, par compte, jamais envoyées au serveur |
| 2.8 | Si l'application est aussi sur le serveur, les règles du serveur s'appliquent | La commande du serveur part, avec ses contrôles ; aucun repli personnel si elle est refusée | identique |
| 2.9 | Clic droit sur un message ou une personne, « Applications » | Même menu, avec « App personnelle » à côté du nom | identique |

## Exécution

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 3.1 | Fonctionne dans les serveurs, messages privés et groupes | Même règle | identique |
| 3.2 | Discord n'a pas de conversation écrite chiffrée de bout en bout (non sourcé) | Jamais dans une conversation secrète | adapté à rcord |
| 3.3 | Jeton valable 15 minutes, première réponse en 3 secondes | 15 minutes ; 5 secondes pour une commande `/`, 3 pour un clic droit, comme pour un robot de serveur | adapté à rcord : délais de J50a gardés |
| 3.4 | Cinq suites au plus pour une application seulement personnelle | Cinq suites | identique |
| 3.5 | `authorizing_integration_owners` nomme l'installateur | `integration_type: user_install` ; l'installateur est toujours la personne de l'interaction | adapté à rcord : voir 4.4 |
| 3.6 | `member` et `resolved.members` décrivent les membres du serveur | Jamais envoyés à une application personnelle : ni surnom, ni rôle, ni permission, ni date d'arrivée | adapté à rcord : vie privée |
| 3.7 | `app_permissions` dans une conversation : fichiers, liens, mention générale | Toujours 0 : elle ne dit rien de la personne ni du salon | adapté à rcord : vie privée |
| 3.8 | `locale` de la personne | Langue de l'interface, toujours `fr` aujourd'hui | adapté à rcord |
| 3.9 | L'application ne lit rien d'autre que l'interaction | Même règle, vérifiée par les tests e2e | identique |
| 3.10 | Clic droit sur un message : l'objet message complet | Son texte et l'identité publique de son auteur, sans fichier, embed ni réponse | adapté à rcord : l'adresse d'un fichier ouvrirait un salon privé |
| 3.11 | — | Demande de message non acceptée, personnes qui se bloquent : la commande est refusée | adapté à rcord : règles de J63a |
| 3.12 | — | Conversation avec un robot et notes personnelles : pas de commande personnelle | adapté à rcord : le bot officiel garde sa propre voie |

## Réponse

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 4.1 | Une réponse publique demande que la personne puisse écrire dans le salon | Tous les droits de la personne sont relus au moment de la réponse : écrire, fichiers, mentions générales, mode lent, exclusion temporaire, règlement, filtre anti-raid | adapté à rcord : plus large |
| 4.2 | `USE_EXTERNAL_APPS` refusé : réponse visible de la personne seule | Même règle ; la personne le lit avant de lancer | identique |
| 4.3 | En-tête « <pseudo> a utilisé /commande » (non sourcé) | « Utilisé par <pseudo> », puis « utilisateur supprimé » après la suppression du compte | adapté à rcord : libellé du lot |
| 4.4 | Tout le monde peut cliquer sur les boutons d'une réponse publique (non sourcé) | Seule la personne qui a lancé la commande le peut ; les autres les voient inactifs | adapté à rcord : cliquer donnerait leur identité à une application qu'ils n'ont pas choisie |
| 4.5 | AutoMod et les applications externes (non sourcé) | AutoMod lit la réponse comme un message de la personne, sanctions comprises | adapté à rcord : règle du lot |
| 4.6 | Bloquer la personne ou le robot replie le message (non sourcé) | Le message est replié pour qui bloque ou ignore la personne, ou bloque le robot | adapté à rcord : « ignorer » en plus |
| 4.7 | L'application sait pourquoi sa réponse est refusée | Un seul refus, `40196`, sans raison ; la raison est montrée à la personne | adapté à rcord : une raison dirait à l'application une sanction, un droit ou une règle du serveur |
| 4.8 | La personne peut supprimer la réponse de l'application qu'elle a lancée (non sourcé) | Même règle | adapté à rcord : elle répond de ce message |
| 4.9 | — | La réponse refusée d'une commande déjà annoncée par « réfléchit… » disparaît du salon | adapté à rcord |

## Administration

| N° | Discord | rcord | Marque |
|---|---|---|---|
| 5.1 | Permission `USE_EXTERNAL_APPS`, serveur et salon, accordée au départ | Même permission, même départ ; le journal d’audit la nomme quand elle change | identique |
| 5.2 | Permission `USE_APPLICATION_COMMANDS` | Absente : elle n'existait pas avant et ce jalon ne l'ajoute pas | non fait : hors du jalon |
| 5.3 | Réglage de chaque commande par rôle et par salon (Intégrations) | `default_member_permissions` seulement, comme avant | non fait : hors du jalon |
| 5.4 | — | Serveurs existants : un salon dont un robot était écarté refuse aussi les applications personnelles en public | adapté à rcord : l'interdiction de l'équipe reste valable |
| 5.5 | Robot banni du serveur (non sourcé) | L'application ne s'y utilise pas non plus pour soi ; membre du serveur, son robot doit voir le salon | adapté à rcord : décision de l'équipe respectée |
| 5.6 | — | Un modèle de serveur plus ancien que cette permission ne la donne à personne | adapté à rcord : le plus prudent |
