# Parité — appels chiffrés de bout en bout (J62b)

Sources consultées avant le code, fiche marquée à la fin du jalon. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`). L’accord de clés est décrit dans `voix-groupe-mls-j62a.md`.

## Sources consultées (26 décembre 2026)

- Livre blanc du protocole DAVE : `https://daveprotocol.com/` (clé par émetteur et par époque, AES-128-GCM à étiquette tronquée de 8 octets, compteur, plages claires par codec, marqueur de fin de trame, transitions).
- `https://support.discord.com/hc/en-us/articles/38749827197591-A-V-E2EE-Enforcement-for-Non-Stage-Voice-Calls` (chiffrement obligatoire hors conférences, clients non compatibles refusés).
- `https://docs.discord.com/developers/topics/voice-connections` (fermeture `4017` d’un client vocal sans DAVE, robots compris).
- `https://discord.com/blog/every-voice-and-video-call-on-discord-is-now-end-to-end-encrypted` (tous les appels, conférences exceptées).

## Périmètre et réglage

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Tous les salons vocaux et appels privés sont chiffrés, sans réglage | réglage par salon vocal (« Gérer les salons ») et par conversation, « Non chiffré » au départ ; il vaut pour le prochain appel | adapté à rcord : fonction expérimentale, l’identité des participants n’est pas encore vérifiée, et les robots de musique perdraient la parole |
| 2 | Appels privés et de groupe | même choix par conversation, ouvert à tout participant, depuis l’en-tête | adapté à rcord : même raison |
| 3 | Conférences exclues | exclues : le réglage n’existe pas, le serveur refuse (400) et la fenêtre du salon le dit | identique |
| 4 | Voix, caméra et partage d’écran avec son | mêmes médias, plus le chuchotement, par le serveur vocal ; en P2P, la voix est directe, la caméra et l’écran passent chiffrés par le relais WebSocket (depuis J62c) | adapté à rcord : le P2P de rcord ne porte pas la vidéo |
| 5 | Table de sons mixée dans l’appel | sons joués par chaque appareil à partir d’un événement du serveur, en dehors du chiffrement | adapté à rcord : mécanisme d’origine de la table de sons, limite écrite dans `voice-e2ee.md` |
| 6 | Taille d’un appel | 64 personnes au plus dans un appel chiffré, la 65e lit pourquoi | adapté à rcord : borne du groupe MLS |

## Trames

| # | DAVE | rcord | Marque |
| --- | --- | --- | --- |
| 7 | Clé par émetteur et par époque tirée de l’exportateur MLS | même principe, une clé par feuille ; pas de renouvellement à l’intérieur d’une époque | adapté à rcord : compteur de 32 bits sans rotation, envoi arrêté avant sa fin |
| 8 | AES-128-GCM, étiquette de 8 octets, compteur dans la trame | identique, compteur commun à tous les médias d’une connexion | identique |
| 9 | Opus entièrement chiffré ; plages claires pour VP8, VP9 et H.264 | mêmes plages ; les unités H.264 non reconnues sont retirées au lieu d’être laissées en clair | adapté à rcord : moins d’octets lisibles par le serveur |
| 10 | AV1 et H.265 pris en charge | non proposés dans un appel chiffré | non fait : leur découpage n’a pas été relu |
| 11 | Trame en clair acceptée pendant une transition | jamais, dans aucun sens | adapté à rcord : un salon chiffré ne revient jamais au clair |
| 12 | Anciennes clés gardées 10 s | 5 s à la lecture, 0,5 s avant d’envoyer avec la nouvelle | adapté à rcord : valeurs plus courtes, essayées sur réseau local |
| 13 | Le client d’un partant ne lit plus la suite | départ : 2 s au plus sur l’ancienne époque, puis envoi suspendu | identique |

## Clients qui ne chiffrent pas

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 14 | Connexion refusée (`4017`) | entrée et déplacement refusés (`40162`), avec un message qui dit quoi faire | identique |
| 15 | Robots vocaux tenus de chiffrer | un robot garde sa place, n’entend rien et n’est pas entendu ; il l’apprend par `VOICE_SERVER_UPDATE.encrypted` et les participants le lisent | adapté à rcord : les SDK de rcord n’ont pas de module MLS |

## Interface et états

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 16 | Cadenas vert et « Chiffré de bout en bout » dans l’appel | bouclier et « Chiffré (expérimental) » ; vert seulement pendant l’envoi, hors bascule de clé | adapté à rcord : pas de promesse complète avant la vérification des participants |
| 17 | État visible avant d’entrer | bouclier et texte sur le salon, l’en-tête de la conversation et la bannière d’appel ; « non chiffré » dit aussi | adapté à rcord : les deux états existent |
| 18 | Code de confidentialité et vérification des participants | livrés par J62c, voir `appels-verification-j62c.md` | adapté à rcord : liste des détenteurs des clés au lieu d’une vérification personne par personne |
| 19 | Échec de l’accord | après 5 s : « La sécurisation de l’appel a échoué… », puis l’annonce du retour ; les personnes hors de l’accord sont nommées | adapté à rcord : Discord ferme la connexion |
| 20 | Hors ligne | envoi suspendu 2 s après la coupure, message, reprise automatique | adapté à rcord : même raison |
| 21 | Téléphone, clavier, lecteur d’écran | réglage au clavier, zones `alert` et `status`, 390 px | identique |

## Interactions

| # | Fonction | rcord | Marque |
| --- | --- | --- | --- |
| 22 | Clips et replay vocal | travaillent sur l’appareil, avant le chiffrement ou après le déchiffrement ; les accords demandés ne changent pas | identique |
| 23 | Aperçu miniature d’un partage d’écran | aucun dans un appel chiffré, et la carte le dit | adapté à rcord : la vignette passe par le serveur, qui verrait l’écran |
| 24 | Suppression de bruit, détection de la voix, flou, qualité de partage | avant l’encodage, inchangés | identique |
| 25 | Tableau blanc, visionnage commun, jeux, activités | inchangés, en dehors du chiffrement de l’appel | identique |
| 26 | Journal d’audit | le changement du réglage y figure comme les autres changements de salon | identique |
