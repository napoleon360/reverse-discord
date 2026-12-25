# Parité — accord de clés de groupe MLS pour la voix (J62a)

Sources consultées avant le code, fiche marquée à la fin du jalon. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`). J62a ne livre que l’accord de clés : le chiffrement du média et tout ce que l’utilisateur voit du chiffrement sont hors de ce jalon.

## Sources consultées

- Livre blanc du protocole DAVE, version 1.1.4 : `https://daveprotocol.com/` (MLS RFC 9420 ; la passerelle vocale est le service de livraison et l’expéditeur externe du groupe ; propositions `Add` et `Remove` signées par la passerelle (opcode 27), paquet de clés du client (opcode 26), Commit et Welcome envoyés par un membre (opcode 28), Commit annoncé à tous (opcode 29), Welcome aux seuls ajoutés (opcode 30), Commit ou Welcome invalide signalé (opcode 31) ; le premier Commit valide d’une époque l’emporte ; transitions préparées puis exécutées (opcodes 21 à 24) avec anciennes clés gardées 10 s ; suite `DHKEMP256_AES128GCM_SHA256_P256` ; identité MLS = identifiant d’utilisateur sur 64 bits ; le client refuse une proposition `Add` pour un utilisateur qu’il n’attend pas et un Commit qui porte des propositions inattendues ou une identité en double ; code de confidentialité de 30 chiffres en 6 blocs de 5, empreinte de vérification par paire de 45 chiffres).
- Annonce : `https://discord.com/blog/meet-dave-e2ee-for-audio-video` (chiffrement de bout en bout de l’audio et de la vidéo des appels privés, des appels de groupe, des salons vocaux et des streams Go Live ; les salons de scène en sont exclus ; les messages texte ne sont pas concernés ; code de confidentialité dans le panneau de la connexion vocale ; vérification d’un participant depuis son profil).
- `https://discord.com/blog/bringing-dave-to-all-discord-platforms` et `https://discord.com/blog/every-voice-and-video-call-on-discord-is-now-end-to-end-encrypted` (déploiement sur toutes les plateformes, puis chiffrement de bout en bout de tous les appels).
- Article d’aide `https://support.discord.com/hc/en-us/articles/25968222946071` (chiffrement de bout en bout de l’audio et de la vidéo) : la page a refusé la lecture directe (403) ; son contenu n’est connu que par les extraits des moteurs de recherche (icône de cadenas, code de confidentialité, vérification par utilisateur).
- Analyse de l’Electronic Frontier Foundation sur DAVE (lecture d’appoint, sans élément de protocole nouveau).

## Périmètre

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Appels privés et appels de groupe | groupe MLS pour tout appel privé (MP ou groupe de MP) | identique |
| 2 | Salons vocaux de serveur | groupe MLS pour tout salon vocal | identique |
| 3 | Streams Go Live | le partage d’écran et la caméra passent par la même connexion vocale : leurs participants sont dans le même groupe | identique |
| 4 | Salons de scène exclus | aucun groupe dans un salon de scène : le serveur refuse le paquet de clés (`unsupported`) et le client s’arrête (« Les salons de conférence n’ont pas encore de groupe chiffré. » en mode développeur) | identique |
| 5 | Messages texte non concernés | les messages gardent leur propre chiffrement de bout en bout, celui des conversations secrètes (J30, v3 en J59b) | adapté à rcord : les conversations secrètes existent déjà, indépendantes de la voix |

## Protocole

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 6 | MLS (RFC 9420) | `openmls` 0.9 avec `openmls_rust_crypto`, MLS 1.0 | identique |
| 7 | Suite `DHKEMP256_AES128GCM_SHA256_P256` | suite `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`, la suite obligatoire de la RFC, toute autre refusée par le serveur et les clients | adapté à rcord : suite obligatoire de la RFC, entièrement en Rust pur dans le module WebAssembly |
| 8 | La passerelle vocale est le service de livraison et l’expéditeur externe | le gateway de `rcord-server` est le service de livraison ; seul expéditeur externe, il signe les propositions avec une clé d’instance tirée au premier message MLS et gardée en mémoire | identique |
| 9 | Identité MLS = identifiant d’utilisateur sur 64 bits | identifiant d’utilisateur sur 8 octets gros-boutistes ; le serveur refuse un paquet dont l’identité n’est pas l’utilisateur authentifié | identique |
| 10 | Clé de session éphémère par appel ; clé d’identité persistante facultative sur ordinateur | clé de session vocale tirée à chaque connexion vocale, jamais exportée du module ; aucune clé d’identité persistante | non fait : la clé persistante ne sert qu’à la vérification entre appels, hors de ce jalon comme la vérification |
| 11 | Paquet de clés publié par le client (opcode 26) | opcode 17 du gateway, 2 048 octets au plus, 6 par minute | identique |
| 12 | Propositions `Add` et `Remove` de la passerelle (opcode 27) | `VOICE_MLS_PROPOSALS`, un lot immuable par époque, envoyé aux seuls membres | identique |
| 13 | Le premier Commit valide de l’époque l’emporte | le premier Commit valide reçu est retenu, les suivants refusés avec l’époque attendue | identique |
| 14 | Tout membre peut engager les propositions en attente | un engageur désigné (le premier de l’ordre de passage : le plus ancien arrivé, tant que personne n’a reculé), remplacé au bout de 5 s ou dès son départ | adapté à rcord : un seul Commit utile par époque au lieu d’une course entre tous les membres |
| 15 | Commit annoncé à tous, Welcome aux seuls ajoutés (opcodes 29 et 30) | `VOICE_MLS_COMMIT` aux membres de l’époque précédente, `VOICE_MLS_WELCOME` aux seuls ajoutés, chaque événement adressé à la clé de session de son destinataire | identique |
| 16 | Commit ou Welcome invalide signalé (opcode 31), puis nouvel ajout | tout échec de lecture que seul l’engageur peut causer est signalé (opcode 20), y compris, pour un arrivant qui n’a encore appliqué aucun Commit, un désaccord avec ce que relaie le serveur ; ce qu’un tiers pourrait causer est refusé par le serveur avant diffusion ; dans tous les cas le client jette sa session et publie un paquet neuf, le serveur retire l’ancienne feuille et ajoute la nouvelle | adapté à rcord : un échec qui tient à l’état ou à l’horloge du client ne fait que republier ; le signalement sert aussi à confier les lots suivants à un autre engageur ; un client d’une version antérieure ne signale pas tous ces cas |
| 17 | Le client refuse un `Add` inattendu, des propositions inattendues ou une identité en double | mêmes refus dans `rcord-mls` (`client.rs`) | identique |
| 18 | Un retrait ouvre une nouvelle époque | toujours, même pour un membre seul | identique |
| 19 | Transitions préparées puis exécutées, anciennes clés gardées 10 s (opcodes 21 à 24) | aucune transition : le média n’est pas encore chiffré | non fait : relève du chiffrement du média et des transitions sans coupure, hors de ce jalon |
| 20 | Taille d’un groupe | 64 membres au plus, la taille d’une salle du SFU (`group_full` au-delà) | adapté à rcord : borne du SFU de rcord |
| 21 | Le serveur ne connaît aucun secret d’époque | prouvé par `e2e_j62a_voice_mls::no_message_seen_by_the_server_carries_an_epoch_secret` | identique |

## Interface

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 22 | Icône de cadenas « chiffré de bout en bout » dans l’appel | aucun badge tant que le média n’est pas chiffré | non fait : le badge suppose le chiffrement du média et la vérification, hors de ce jalon |
| 23 | Code de confidentialité de l’appel (30 chiffres) | l’authentificateur d’époque est calculé et exposé à l’interface, sans code lisible | non fait : code lisible et comparaison hors de ce jalon |
| 24 | Vérification d’un participant (45 chiffres) | aucune | non fait : vérification entre membres hors de ce jalon |
| 25 | Détails du chiffrement dans le panneau de connexion | mode développeur : état de synchronisation, époque, membres et début de l’authentificateur dans l’onglet Connexion du dock vocal | adapté à rcord : diagnostic réservé au mode développeur tant que le chiffrement du média n’existe pas |
| 26 | Participant sans chiffrement de bout en bout (ancien client) | robots, SDK et anciens clients restent hors du groupe sans rien bloquer | non fait : politique par salon et avertissement hors de ce jalon, robots et SDK à rattacher avec le chiffrement du média |

## États

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 27 | Chargement | « chargement du module… » puis « fondation du groupe… » ou « en attente d’accueil… », puis « synchronisé » (mode développeur) | adapté à rcord : état réservé au mode développeur tant que le média n’est pas chiffré |
| 28 | Erreur | « indisponible » avec sa raison (module non chargé, session refusée, module arrêté, salon de conférence, groupe complet) ; « resynchronisation… » après un Commit ou un Welcome refusé, avec un budget de 5 paquets de clés par minute ; la voix continue | adapté à rcord : sans chiffrement du média, un échec du groupe ne coupe rien |
| 29 | Hors ligne et reprise | événements en retard ignorés par `group_id` et époque ; après une reconnexion, nouveau paquet de clés et nouvel ajout | identique |
| 30 | Téléphone | même onglet Connexion à 390 × 844 (dock dans le tiroir des membres) | adapté à rcord : réservé au mode développeur, comme sur ordinateur |
