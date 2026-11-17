# Mesures de performance

Ce document donne les mesures réellement faites au jalon J8, leur matériel, leurs commandes et leur comparaison aux cibles du cahier des charges (`docs/cahier-des-charges.md`, section 1 et exigences N-PERF). Il remplace la version précédente, qui ne décrivait qu’un protocole et ne contenait aucun chiffre.

**Aucune de ces mesures ne vaut pour le Raspberry Pi 4.** Elles ont toutes été faites sur le poste de développement Windows décrit ci-dessous, en boucle locale (client et serveur sur la même machine). Les cibles qui visent le Pi (charge processeur du Pi, réseau local réel, coupure de courant) restent **à mesurer sur le Pi** ; aucun chiffre n’en est déduit par règle de trois. La comparaison avec Discord est décrite (section 9) mais n’a pas été exécutée : il n’y a ici aucun chiffre de Discord.

**Mise à jour du 12 novembre 2026, passe de finition.** La recherche a été corrigée après J8 et une troisième campagne (`m3`) a été faite sur les exécutables finaux. Les sections 3.2 (lignes de recherche), 5, 6, 7 (lignes de `rcord-db`) et 8 (tailles) gardent les valeurs de J8, relevées sur le commit `206a5ad` ; les valeurs à jour sont dans la colonne `m3` de la section 2.3 et dans la section 12, et le tableau de la section 9 est à jour.

## 1. Conditions

| | |
| --- | --- |
| Date | 12 novembre 2026, de 11 h 51 à 12 h 44 (heure de Paris) ; deux campagnes de charge, section 2.3 |
| Processeur | AMD Ryzen 7 7800X3D, 8 cœurs, 16 fils d’exécution, fréquence nominale 4,2 GHz |
| Mémoire | 32 Go (2 × 16 Go DDR5 CMK32GX5M2B5200C40, 5 200 MT/s configurés) |
| Carte mère, disque | MSI MS-7E26, SSD NVMe Crucial P3 de 2 To (CT2000P3PSSD8) |
| Système | Windows 11 Professionnel 10.0.26300, 64 bits |
| Chaîne Rust | `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`, cible `x86_64-pc-windows-msvc`, LLVM 23.1.1 |
| Interface | Node.js 24.12.0, Vite 6.4.6, Chrome 157.0.8103.40 sans interface (`puppeteer-core`, `headless: "new"`) |
| Profil de compilation | `release` du `Cargo.toml` du workspace : `lto = "thin"`, `codegen-units = 1`, `strip = true` ; les bancs Criterion utilisent le profil `bench`, qui en hérite |
| Réseau | boucle locale (`127.0.0.1`) pour le serveur, le SFU et les clients Rust ; l’IP du réseau local (`192.168.1.127`) comme candidat ICE du SFU pour Chrome dans le test de fumée |
| Commit de départ | `31ed182` (jalon J7) plus l’arbre de travail de J8 (`tools/loadtest`, banc `crates/rcord-db/benches/history_search.rs`) ; `rcord-server` et `rcord-voice` n’ont pas changé depuis J7 |

**Mémoire.** Sous Windows, il n’y a pas de « RSS » au sens de Linux. Deux grandeurs sont relevées pour chaque processus, par `Get-Process -Id <pid>` toutes les 500 ms :

- le **working set** (`WorkingSet64`), pages physiques résidentes du processus, pages partagées comprises : c’est l’équivalent le plus proche du RSS de Linux ;
- la **mémoire privée** (`PrivateMemorySize64`), mémoire validée propre au processus.

Les tableaux donnent le minimum, la moyenne et le maximum sur la phase, en Mio (2²⁰ octets).

**Processeur.** Le temps processeur consommé (`TotalProcessorTime`, utilisateur et noyau) est relevé au même rythme ; la charge d’une phase est la différence de temps processeur divisée par la durée murale, exprimée en pourcentage d’**un** fil d’exécution (100 % = un fil entièrement occupé), et entre parenthèses en pourcentage de la machine entière (16 fils). Windows compte ce temps par tranches d’environ 15,6 ms : une charge très faible sur une courte phase peut se lire 0 %.

**Latences.** Elles sont mesurées par `rcord-loadtest` avec une horloge monotone du processus, en microsecondes, et publiées en millisecondes avec trois décimales. Les centiles sont au rang le plus proche (p50, p95, p99). Une réponse 429 du limiteur n’entre jamais dans les centiles : elle est comptée à part, comme toute erreur.

## 2. Outils et commandes

### 2.1 `rcord-loadtest` (`tools/loadtest`)

Le paquet `rcord-loadtest` a été réécrit en J8. Son invocation d’origine (sans sous-commande) reste celle de la diffusion par le gateway ; quatre sous-commandes s’y ajoutent :

| Commande | Ce qu’elle fait |
| --- | --- |
| `rcord-loadtest --api <url> --url <ws> setup --state <fichier> [--members 11] [--corpus-channels 10]` | inscrit un propriétaire et `--members` membres par l’API, crée un serveur, `--corpus-channels` salons texte (dont « general ») et un salon `sondes`, une invitation, et écrit ces comptes et identifiants dans un fichier JSON |
| `rcord-loadtest seed --state <fichier> [--messages 100000]` | **serveur arrêté**, ouvre la base de `DATABASE_URL` par `rcord_db::Db::connect` et insère les messages par `rcord_db::repos::messages::insert` (les déclencheurs FTS5 indexent chaque message), répartis en tourniquet sur les salons et les auteurs ; contenu déterministe (4 à 18 mots d’un vocabulaire de 96 mots français) avec quatre marqueurs de fréquence connue : `zircon` dans 0,1 % des messages, `lanterne` dans 1 %, `cerise` dans 10 %, `projet` dans 50 % ; vérifie ensuite par une recherche FTS5 que l’index contient exactement ces comptes et les écrit dans le fichier |
| `rcord-loadtest --api <url> rest --state <fichier>` | mesure, une requête à la fois, la dernière page de 50 messages du premier salon (300 fois), le défilement complet de ce salon par `before` (une page par requête), six recherches (200 fois chacune) et l’envoi de messages (200 fois) ; vérifie le nombre de messages de chaque page et le `total` de chaque recherche |
| `rcord-loadtest --api <url> --url <ws> --clients <n> --messages <m> --interval-ms <ms> --state <fichier>` | ouvre `n` connexions gateway (comptes du fichier en tourniquet), attend leur `READY`, puis envoie `m` messages de sonde par l’API dans le salon `sondes` ; chaque connexion relève l’heure d’arrivée de chaque `MESSAGE_CREATE` |
| `rcord-loadtest --api <url> --url <ws> voice --state <fichier> --participants <n> --seconds <s>` | ouvre une connexion gateway par participant, `POST /voice/join` puis `POST /voice/sfu` avec un vrai client WebRTC `str0m` (`rcord_voice::client::SfuClient`) sur une socket UDP réelle ; une fois tout DTLS-SRTP établi, chaque orateur envoie une trame de 120 octets toutes les 20 ms (horodatée dans les 8 premiers octets) ; chaque participant compte les trames reçues de chaque autre et la latence de relais |

Le générateur respecte les limites du serveur, qui n’ont pas été modifiées : 20 envois par 10 s et 30 recherches par 10 s et par compte, et par adresse 120 requêtes en rafale puis 20 par seconde (10 par seconde pour l’envoi). D’où les pauses de 60 ms entre deux lectures et de 150 ms entre deux envois, et la rotation sur les 12 comptes du fichier. Toutes les requêtes viennent de `127.0.0.1` : aucune adresse n’est simulée par `X-Forwarded-For`. Le corpus est inséré directement dans la base parce qu’à 20 messages par 10 s et par compte, et 20 inscriptions par adresse, 100 000 messages par l’API auraient demandé plusieurs heures.

### 2.2 Campagne de mesure

La campagne a été lancée par un script PowerShell hors du dépôt (`scratchpad\J8\tools\campaign.ps1`), qui pose pour **tous** les processus `DATABASE_URL`, `RCORD_DATA_DIR` et `RCORD_ATTACHMENT_DIR` dans un dossier jetable, et en plus :

```text
RUST_LOG=info
RCORD_HTTP_BIND=127.0.0.1:18180
RCORD_PUBLIC_HOST=127.0.0.1
RCORD_VOICE_BIND=127.0.0.1:18182
RCORD_VOICE_PUBLIC_PORT=18182
RCORD_VOICE_CONTROL_BIND=127.0.0.1:18181
RCORD_VOICE_CONTROL_ADDR=127.0.0.1:18181
RCORD_VOICE_TOKEN_SECRET=<secret de 42 caractères>
```

Les autres variables gardent leur valeur par défaut (200 connexions gateway au plus, battement toutes les 45 s). Ordre des phases, chacune mesurée par l’échantillonneur `Get-Process` :

1. `rcord-voice.exe` puis `rcord-server.exe` démarrés sur une base neuve ; repos de 20 s.
2. `setup --members 11 --corpus-channels 10` (12 comptes, 10 salons de corpus).
3. serveur arrêté ; `seed --messages 100000` ; serveur relancé sur la même base ; repos de 20 s.
4. `rest` (valeurs par défaut : `--samples 300 --search-samples 200 --posts 200 --read-pause-ms 60 --post-pause-ms 150`).
5. diffusion : `--clients 50`, puis `100`, puis `200`, chaque fois `--messages 300 --interval-ms 200 --connect-timeout-secs 40`.
6. voix : `voice --participants 6 --seconds 30`, puis `--participants 10` (tous orateurs).
7. repos de 20 s après la charge ; arrêt des processus par leur PID.

### 2.3 Deux campagnes

La campagne de référence (`m1`, de 11 h 51 à 12 h 02) a tourné pendant qu’un agent parallèle lisait le code du dépôt pour écrire les guides (de 11 h 46 à 12 h 00 environ, lectures de fichiers et requêtes sur le graphe du code, sans compilation) : elle recouvre les phases de repos, `setup`, `seed`, `rest` et la diffusion à 50 et 100 connexions. Une seconde campagne identique (`m2`, de 12 h 34 à 12 h 44) a donc été lancée, machine au repos (seuls le navigateur de l’utilisateur et le système tournaient). Les sections 3 à 5 donnent les chiffres de `m1` ; ceux de `m2`, résumés ici, mènent aux mêmes verdicts.

| Mesure | `m1` | `m2` (machine au repos) | `m3` (passe de finition, machine au repos) |
| --- | --- | --- | --- |
| `seed` de 100 000 messages | 40,6 s (2 465 messages/s) | 25,7 s (3 887 messages/s) | 30,3 s (3 298 messages/s) |
| Livraison gateway p50 / p95 / p99, 50 connexions | 1,431 / 1,901 / 5,900 ms | 1,526 / 2,058 / 6,718 ms | 1,885 / 2,516 / 7,745 ms |
| idem, 100 connexions | 1,693 / 2,320 / 6,813 ms | 1,776 / 2,643 / 7,532 ms | 2,314 / 3,192 / 9,027 ms |
| idem, 200 connexions (refus 429 au raccordement) | 2,181 / 3,332 / 6,188 ms (161) | 2,336 / 3,446 / 8,049 ms (161) | 2,848 / 4,046 / 17,083 ms (159) |
| Raccordement p99, 200 connexions | 511,142 ms | 510,722 ms | 521,697 ms |
| `rcord-server`, processeur à 50 / 100 / 200 connexions | 1,40 / 3,67 / 6,54 % d’un fil | 2,00 / 3,08 / 5,29 % d’un fil | 2,20 / 6,17 / 8,20 % d’un fil |
| `rcord-server`, working set max à 200 connexions | 116,4 Mio | 115,0 Mio | 115,5 Mio |
| Dernière page de 50, p50 / p95 / p99 | 2,587 / 5,913 / 8,945 ms | 1,537 / 7,231 / 7,461 ms | 1,526 / 7,075 / 7,348 ms |
| Défilement par `before`, p95 (messages lus) | 6,757 ms (10 000) | 7,127 ms (10 000) | 5,665 ms (10 000) |
| `POST` d’un message, p95 | 2,093 ms | 2,764 ms | 3,117 ms |
| Recherche `zircon` (0,1 %), p95 | 7,051 ms | 7,001 ms | 6,085 ms |
| Recherche `lanterne` (1 %), p95 | 13,512 ms | 13,963 ms | 7,400 ms |
| Recherche `cerise` (10 %), p95 | 98,666 ms | 107,338 ms | 19,337 ms |
| Recherche `projet` (50 %), pertinence, p50 / p95 | 213,183 / 449,565 ms | 217,407 / 465,288 ms | **44,367 / 48,140 ms** |
| Recherche `projet` (50 %), date, p50 / p95 | 228,093 / 462,496 ms | 234,791 / 491,143 ms | **18,276 / 19,808 ms** |
| Recherche `projet lanterne`, p95 | 19,223 ms | 21,894 ms | 8,400 ms |
| Voix, 6 participants : reçues, relais p95, processeur de `rcord-voice` | 45 000 / 45 000, 0,597 ms, 5,49 % | 45 000 / 45 000, 0,555 ms, 1,65 % | 45 000 / 45 000, 0,567 ms, 2,99 % |
| Voix, 10 participants : reçues, relais p95, processeur de `rcord-voice` | 135 000 / 135 000, 1,334 ms, 9,19 % | 135 000 / 135 000, 1,362 ms, 6,29 % | 135 000 / 135 000, 1,351 ms, 1,86 % |
| `rcord-voice`, working set max (10 participants) | 14,8 Mio | 15,0 Mio | 14,5 Mio |
| `rcord-server` au repos après la charge, working set / privée | 79,7 / 73,5 Mio | 82,5 / 75,8 Mio | 79,2 / 73,5 Mio |

Les latences varient de quelques dixièmes de milliseconde d’une campagne à l’autre ; la charge processeur du SFU varie davantage (5,49 % puis 1,65 % d’un fil à 6 participants) : sur des phases de 30 s, elle est à prendre comme un ordre de grandeur.

### 2.4 Autres mesures

- Bancs Criterion : `cargo bench -p rcord-voice` (bancs `rtp_router` et `srtp_pipeline`) et `cargo bench -p rcord-db --bench history_search`.
- Taille des binaires : `cargo build --release -p rcord-server -p rcord-voice -p rcord-cli -p rcord-loadtest -p rcord-desktop`, puis la taille des `.exe` de `target/release`.
- Paquet de l’interface : `npx vite build` sur une copie hors dépôt de `apps/desktop/ui`, puis lecture des octets de `dist/` et compression par Node 24.12.0 (`zlib.gzipSync` aux niveaux 6 et 9, `brotliCompressSync` qualité 11).
- Démarrage du serveur : script Node qui lance `target/release/rcord-server.exe` avec une base jetable et interroge `/health` toutes les 2 ms environ jusqu’à la première réponse 200, dix fois de suite.
- Démarrage à froid de l’interface, ouverture d’un grand salon, délai d’un message entre deux navigateurs : test de fumée Chrome de J8 (section 6).

## 3. Messagerie et gateway

### 3.1 Diffusion par le gateway

Une sonde est un message posté par l’API ; la latence de livraison va de l’instant qui précède le `POST` à la réception du `MESSAGE_CREATE` par chaque connexion. Le « raccordement » va du début de la tentative de connexion WebSocket acceptée à la réception de `READY`.

| Connexions | Établies | Refus 429 pendant la montée | Raccordement p50 / p95 / p99 | Livraison p50 / p95 / p99 / max | Livraisons reçues | `POST` des sondes p50 / p95 / p99 |
| --- | --- | --- | --- | --- | --- | --- |
| 50 | 50 | 0 | 20,802 / 23,464 / 23,966 ms | 1,431 / 1,901 / 5,900 / 7,642 ms | 15 000 / 15 000 | 1,796 / 2,339 / 6,472 ms |
| 100 | 100 | 0 | 38,030 / 41,486 / 42,649 ms | 1,693 / 2,320 / 6,813 / 11,949 ms | 30 000 / 30 000 | 2,113 / 2,680 / 7,298 ms |
| 200 | 200 | 161 | 57,139 / 62,696 / 511,142 ms | 2,181 / 3,332 / 6,188 / 8,622 ms | 60 000 / 60 000 | 2,331 / 3,213 / 6,099 ms |

À 200 connexions, toutes depuis la même adresse, le seau général par adresse (rafale de 120) a refusé 161 tentatives de connexion par un 429, que le client a retentées : la montée a pris 4,1 s (51 ms à 50 connexions, 65 ms à 100). Le p99 de 511 ms du raccordement n’apparaît qu’à 200 connexions, avec ces refus ; il n’a pas été analysé plus avant. Aucune sonde n’a été perdue ni refusée.

| Phase | `rcord-server` : processeur | working set min / moy / max | mémoire privée min / moy / max |
| --- | --- | --- | --- |
| 50 connexions (64,9 s) | 1,40 % d’un fil (0,09 % de la machine) | 29,8 / 37,4 / 43,5 Mio | 22,1 / 29,3 / 35,1 Mio |
| 100 connexions (64,3 s) | 3,67 % (0,23 %) | 43,4 / 57,6 / 69,0 Mio | 37,6 / 50,1 / 60,9 Mio |
| 200 connexions (67,7 s) | 6,54 % (0,41 %) | 57,6 / 93,7 / 116,4 Mio | 52,6 / 88,2 / 110,7 Mio |

La phase comprend la montée en charge et l’envoi des 300 sondes à 5 par seconde.

### 3.2 Routes REST sur un corpus de 100 000 messages

Corpus : 100 000 messages en 10 salons de 10 000, insérés par `seed` en 40,6 s (2 465 messages par seconde, une transaction par message) ; fichiers de la base après l’insertion : 47 297 256 octets. Chaque `total` de recherche renvoyé par le serveur a été comparé au compte écrit par `seed` : aucun écart. Recherche avec la limite par défaut de 25 résultats, dans les 11 salons texte visibles.

| Requête | n | p50 | p95 | p99 | max | Vérification |
| --- | --- | --- | --- | --- | --- | --- |
| `GET /channels/{id}/messages?limit=50`, dernière page d’un salon de 10 000 | 300 | 2,587 ms | 5,913 ms | 8,945 ms | 15,588 ms | 50 messages à chaque réponse |
| idem avec `before=<plus ancien de la page précédente>`, défilement jusqu’au début | 201 | 1,786 ms | 6,757 ms | 7,330 ms | 7,550 ms | 10 000 messages lus, exactement |
| `POST /channels/{id}/messages` | 200 | 1,544 ms | 2,093 ms | 7,144 ms | 9,143 ms | 0 refus |
| recherche `zircon` (100 résultats, 0,1 %), pertinence | 200 | 2,484 ms | 7,051 ms | 7,731 ms | 7,934 ms | total 100 |
| recherche `lanterne` (1 000, 1 %), pertinence | 200 | 10,888 ms | 13,512 ms | 15,472 ms | 17,080 ms | total 1 000 |
| recherche `cerise` (10 000, 10 %), pertinence | 200 | 54,101 ms | 98,666 ms | 105,958 ms | 109,289 ms | total 10 000 |
| recherche `projet` (50 000, 50 %), pertinence | 200 | 213,183 ms | 449,565 ms | 453,082 ms | 481,628 ms | total 50 000 |
| recherche `projet` (50 000), plus récents d’abord | 200 | 228,093 ms | 462,496 ms | 470,273 ms | 489,929 ms | total 50 000 |
| recherche `projet lanterne` (1 000, deux termes), pertinence | 200 | 16,305 ms | 19,223 ms | 21,282 ms | 24,007 ms | total 1 000 |

Pendant ces 268,9 s, `rcord-server` a consommé 44,16 % d’un fil (2,76 % de la machine), surtout pendant les recherches ; working set 12,1 / 20,4 / 23,1 Mio, mémoire privée 4,2 / 12,9 / 15,9 Mio.

Le coût de la recherche croît avec le nombre de messages qui contiennent le terme, pas avec la taille du corpus : un terme rare répond en quelques millisecondes, un terme présent dans la moitié des messages dépasse 200 ms. La requête de `repos/search.rs` compte d’abord **tous** les résultats (`COUNT(*)` sur la jointure FTS5 et `messages`), puis trie toutes les correspondances (par `bm25` ou par identifiant) avant de garder les 25 premières ; c’est la piste à étudier, non mesurée séparément ici.

Les distributions des lectures sont bimodales (p50 d’environ 2 ms, p95 d’environ 6 à 7 ms, y compris sur un serveur peu chargé) ; la cause n’a pas été recherchée.

## 4. Voix par le SFU

Clients `str0m` du module `rcord_voice::client` sur des sockets UDP réelles en boucle locale, contre le vrai `rcord-voice.exe`, après `POST /voice/join` et `POST /voice/sfu` par le vrai serveur. Tous les participants parlent en même temps (cas le plus chargé) : une trame de 120 octets toutes les 20 ms chacun, soit 50 paquets par seconde et par orateur, relayés vers tous les autres (6 participants : 300 paquets entrants et 1 500 sortants par seconde ; 10 participants : 500 et 4 500). Les trames ne sont pas de l’Opus encodé : le SFU ne décode pas le média, seule la taille compte. La latence de relais va de l’écriture de la trame dans le client émetteur à sa sortie du client récepteur : chiffrement SRTP, UDP, déchiffrement et rechiffrement par le SFU, UDP, déchiffrement, ordonnancement des tâches ; ni codec ni tampon de gigue.

| Participants | Négociation de tous (`POST /voice/sfu`) | Trames émises | Reçues / attendues | Perte | Relais p50 / p95 / p99 / max | `rcord-voice` : processeur | working set max | mémoire privée max |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 6 | 130 ms | 9 000 | 45 000 / 45 000 | 0 % | 0,325 / 0,597 / 0,724 / 15,141 ms | 5,49 % d’un fil (0,34 %) | 12,2 Mio | 5,1 Mio |
| 10 | 146 ms | 15 000 | 135 000 / 135 000 | 0 % | 0,757 / 1,334 / 1,523 / 1,948 ms | 9,19 % d’un fil (0,57 %) | 14,8 Mio | 7,6 Mio |

Le test de fumée Chrome (section 6) a vérifié en plus la voix et le partage d’écran entre deux vrais navigateurs par le SFU (DTLS-SRTP, paquets audio reçus des deux côtés, 640 × 360 décodé à 20 images par seconde avec la source factice de Chrome). Ni 6 Mbit/s, ni 30 images par seconde, ni cinq spectateurs n’ont été mesurés.

## 5. Mémoire au repos et après la charge

| Phase | `rcord-server` working set / privée (max) | `rcord-voice` working set / privée (max) |
| --- | --- | --- |
| repos, base neuve (19,4 s) | 11,8 / 4,3 Mio | 6,7 / 2,1 Mio |
| repos, 100 000 messages (19,2 s) | 11,1 / 3,8 Mio | 6,7 / 2,0 Mio |
| repos après toute la charge (19,2 s) | 79,7 / 73,5 Mio | 11,4 / 4,4 Mio |

Au repos, les deux processus ne consomment aucun temps processeur mesurable (0,00 % pour le serveur, 0,08 % d’un fil au plus pour le SFU). Après la charge, le serveur garde environ 80 Mio : la mémoire n’est pas rendue au système une fois les 200 connexions fermées.

Somme des maxima des deux binaires sur toute la campagne : 116,4 + 14,8 = 131,2 Mio de working set (le maximum du serveur, à 200 connexions, et celui du SFU, à 10 participants, n’ont pas été atteints en même temps : c’est une borne haute).

## 6. Interface

### 6.1 Paquet de production

`npx vite build` sur l’arbre final (194 modules) ; Vite affiche `454.17 kB │ gzip: 144.54 kB` pour le JavaScript et `95.10 kB │ gzip: 13.78 kB` pour la feuille de style, en kilo-octets de 1 000 octets. Octets lus dans `dist/` :

| Fichier | Brut | gzip niveau 6 | gzip niveau 9 | brotli qualité 11 |
| --- | --- | --- | --- | --- |
| `assets/index-CuFD4XFl.js` | 454 167 o (443,52 Kio) | 144 535 o (141,15 Kio) | 144 316 o (140,93 Kio) | 120 729 o (117,90 Kio) |
| `assets/index-ByRAsWhR.css` | 95 103 o (92,87 Kio) | 13 784 o (13,46 Kio) | 13 692 o (13,37 Kio) | 11 507 o (11,24 Kio) |
| `index.html` | 401 o | 270 o | 270 o | 161 o |

Au premier chargement dans Chrome, servi par `vite preview` (qui compresse), la page et ses ressources ont transféré 159 920 octets pour 549 671 octets décodés.

### 6.2 Test de fumée Chrome de J8

Scénario hors dépôt (`scratchpad\J8\chrome\scenario.mjs`, mode d’emploi dans le `RUN.md` voisin), contre les vrais `rcord-server.exe`, `rcord-voice.exe` et `rcord-loadtest.exe` en release, interface construite servie par `vite preview` sous la CSP de production (élargie à l’origine de l’API), un navigateur neuf par page. Passage de référence (`smoke-2.log`) : **18 contrôles sur 18**, aucune violation de CSP, aucune exception JavaScript ; un premier passage identique (`smoke-1.log`) avait aussi donné 18 sur 18.

| Mesure | Passage de référence | Premier passage |
| --- | --- | --- |
| Démarrage à froid, connecté (profil neuf, cache vide ; de la navigation à l’existence de « Mon compte » et du bouton du serveur), 5 essais | 209,8 / 237,8 / 227,3 / 228,5 / 228,0 ms, médiane 228,0 ms | médiane 233,8 ms, max 238,7 ms |
| idem, premier rendu de contenu (`first-contentful-paint`), quand Chrome le fournit (4 essais sur 5) | 248 à 280 ms | 248 à 272 ms (3 sur 5) |
| Démarrage à froid sans session, jusqu’au champ « Nom d’utilisateur », 3 essais | 215,3 / 195,9 / 192,3 ms, médiane 195,9 ms | médiane 186,9 ms |
| Ouverture du salon de 10 000 messages (clic jusqu’à 50 messages rendus, le plus récent compris) | 34,4 ms | 31,3 ms |
| Réouverture du même salon après un passage par un autre | 20,9 ms | 17,0 ms |
| « Charger les messages précédents » (50 → 100 messages rendus) | 20,6 ms | non mesuré (contrôle corrigé ensuite) |
| Message tapé chez alice : Entrée → affiché chez bob (dix messages) | 3 à 5 ms, médiane 4 ms | 3 à 5 ms, médiane 3 ms |

Ces temps sont mesurés dans Chrome sans interface, interface et serveur sur la même machine : ils ne disent rien d’un réseau local réel ni d’un Pi qui sert l’interface derrière Caddy.

## 7. Bancs Criterion

Valeurs centrales de Criterion 0.5 (entre crochets, l’intervalle de confiance à 95 %), par itération.

| Banc | Mesure | Temps |
| --- | --- | --- |
| `rcord-voice` `rtp_router` | `rtp_route_unknown_ssrc` (SSRC inconnu) | 618,30 ps [616,89 ; 620,22] |
| | `route_hit_10_peers` (route vers 9 destinataires) | 8,5048 ns [8,4626 ; 8,5769] |
| `rcord-voice` `srtp_pipeline` (harnais en mémoire, DTLS-SRTP réel, une trame Opus de 120 octets d’un orateur vers tous les autres) | `end_to_end/6` (chiffrement, SFU, déchiffrement chez 5 auditeurs) | 36,101 µs [35,885 ; 36,385] |
| | `sfu_only/6` (part du seul SFU) | 19,535 µs [19,390 ; 19,727] |
| | `end_to_end/10` (9 auditeurs) | 73,956 µs [73,392 ; 74,620] |
| | `sfu_only/10` | 39,190 µs [39,058 ; 39,386] |
| `rcord-db` `history_search` (base SQLite sur fichier temporaire, mode WAL, 100 000 messages en 10 salons insérés en 3,0 s en une transaction) | page de 50, la plus récente, salon de 10 000 | 123,92 µs [123,46 ; 124,41] |
| | page de 50 avant le milieu du salon | 124,98 µs [124,22 ; 125,95] |
| | fenêtre de 50 autour du milieu | 391,28 µs [389,96 ; 392,78] |
| | recherche `zircon` (100 résultats), pertinence | 512,14 µs [509,81 ; 514,56] |
| | recherche `lanterne` (1 000) | 8,3366 ms [8,2624 ; 8,4350] |
| | recherche `cerise` (10 000) | 50,266 ms [46,072 ; 54,465] |
| | recherche `projet` (50 000), pertinence | 213,94 ms [191,40 ; 236,58] |
| | recherche `projet` (50 000), date | 213,70 ms [191,18 ; 236,36] |
| | `messages::create` (transaction complète) à côté de 100 000 messages | 349,42 µs [345,28 ; 353,38] |

Criterion a signalé ne pas pouvoir tenir 100 échantillons en 5 s pour les trois recherches les plus lourdes ; il a allongé la mesure de lui-même. Le corpus de ce banc (8 mots d’un vocabulaire de 24, plus les mêmes marqueurs) n’est pas celui de `rcord-loadtest seed`. Lancé par `cargo test --workspace --all-targets` (sans `--bench`), le banc ne construit qu’un corpus de 2 000 messages et exécute chaque mesure une fois, pour garder la CI courte.

## 8. Binaires et démarrage du serveur

Taille des exécutables Windows du profil `release` (symboles retirés) :

| Binaire | Octets | Mio |
| --- | --- | --- |
| `rcord-server.exe` | 11 680 768 | 11,14 |
| `rcord-voice.exe` | 7 213 568 | 6,88 |
| `rcord-cli.exe` | 9 177 088 | 8,75 |
| `rcord-loadtest.exe` | 13 497 344 | 12,87 |
| `rcord-desktop.exe` | 3 791 360 | 3,62 |

Démarrage de `rcord-server.exe` jusqu’à la première réponse 200 de `/health`, dix lancements successifs, `RUST_LOG=off`, sans SFU :

| Base | Médiane | Min | Max |
| --- | --- | --- | --- |
| neuve (le premier lancement crée la base et applique les 13 migrations, les suivants la trouvent à jour) | 31,4 ms | 30,2 ms | 71,4 ms (premier lancement) |
| copie de la base de 100 000 messages (41,5 Mo et son journal WAL) | 32,5 ms | 30,3 ms | 47,9 ms |

Le relevé avance par pas d’environ 15 ms (minuterie de Windows). Le script de campagne PowerShell donnait 520 à 560 ms pour le même démarrage : cette valeur comprend la préparation de `Invoke-WebRequest` et n’est pas retenue.

## 9. Comparaison aux cibles du cahier des charges

« Atteint sur Windows » veut dire : la valeur mesurée sur ce poste, en boucle locale, respecte le seuil ; cela ne dit rien du Pi.

| Cible (cahier) | Valeur obtenue | Verdict |
| --- | --- | --- |
| Section 1 : latence vocale bouche-à-oreille ≤ 80 ms, réseau local, 2 clients, Opus 20 ms | non mesurée (protocole de la section 10, deux PC) ; seul le relais du SFU est mesuré : p95 0,597 ms à 6 participants, 1,334 ms à 10 | à mesurer (deux PC, puis sur le Pi) |
| Section 1 : latence vocale par Internet ≤ 120 ms | non mesurée | à mesurer sur le Pi |
| Section 1 : livraison d’un message ≤ 50 ms au p95, 100 clients connectés | p95 2,320 ms à 100 connexions, 3,332 ms à 200 (boucle locale) | atteint sur Windows ; à mesurer sur le Pi et sur un vrai réseau local |
| Section 1 : 200 connexions gateway simultanées, processeur du Pi < 50 % | 200 établies sur 200, 60 000 livraisons sur 60 000 ; 6,54 % d’un fil du Ryzen | connexions atteintes sur Windows ; processeur à mesurer sur le Pi |
| Section 1 : salon vocal de 10 participants par le SFU, processeur du Pi < 40 % | 10 clients `str0m`, 0 % de perte ; `rcord-voice` à 9,19 % d’un fil du Ryzen | à mesurer sur le Pi |
| Section 1 : 3 salons vocaux de 5 participants, processeur du Pi < 50 % | non mesuré | à mesurer sur le Pi |
| Section 1 : partage d’écran 720p30 puis 1080p30 à 6 Mbit/s, 5 spectateurs, processeur du Pi < 60 % | non mesuré (640 × 360 à 20 images par seconde avec une source factice, un spectateur) | à mesurer sur le Pi |
| Section 1 : mémoire < 300 Mo pour les deux binaires | 131,2 Mio au plus en J8, 130,0 Mio à la campagne `m3` (115,5 + 14,5, somme des maxima de working set, pages projetées par `mmap` comprises) | atteint sur Windows ; à mesurer sur le Pi (RSS) |
| Section 1 : service rétabli en < 30 s après une coupure de courant | non mesuré (systemd jamais exécuté) ; le processus seul répond à `/health` en 31 à 72 ms | à mesurer sur le Pi |
| Section 1 : aucun message perdu ni dupliqué après une coupure réseau < 2 min | non mesuré en J8 (le scénario de J7, rejoué en J8, coupe et relance le serveur sans perte ni doublon) | à mesurer sur le Pi avec une vraie coupure réseau |
| N-PERF-01 : paquet JavaScript compressé < 500 Kio | 132,65 Kio en gzip niveau 6 au démarrage après la refonte, 177,90 Kio avec tous les blocs chargés à la demande (section 13) ; 148,01 Kio à la passe de finition ; 141,15 Kio en J8 | atteint (propriété du paquet construit) |
| N-PERF-01 : première page affichée en < 2 s sur le réseau local | médiane 228,0 ms, max 237,8 ms, cache vide, en boucle locale | atteint sur Windows ; à mesurer sur le réseau local, interface servie par le Pi |
| N-PERF-02 : salon de 10 000 messages ouvert en < 300 ms, pages de 50 | REST p95 5,913 ms (page la plus récente) ; interface 34,4 ms jusqu’aux 50 messages rendus | atteint sur Windows ; à mesurer sur le Pi |
| N-PERF-03 : recherche sur 100 000 messages en < 200 ms au p95 | campagne `m3`, après correction : p95 6,085 ms (0,1 % de résultats), 7,400 ms (1 %), 19,337 ms (10 %), 8,400 ms (deux termes), **48,140 ms (50 %, pertinence) et 19,808 ms (50 %, date)** ; en J8, avant correction : 449,565 et 462,496 ms pour le terme présent dans la moitié des messages (section 12) | **atteint sur Windows** dans tous les cas mesurés ; à mesurer sur le Pi |
| N-PERF-04 : le chemin média n’alloue pas à chaque paquet (table de routage) | tests d’allocations nulles passés dans la suite finale ; recherche d’une route en 8,5 ns | atteint pour la table de routage (portée définie par le cahier) |

`J8.md` cite aussi des identifiants N-PERF-05 à N-PERF-08, et appelle N-PERF-01 la latence de diffusion, N-PERF-02 et 03 la mémoire, F-SRCH-03 la latence de la recherche : ces numéros ne sont pas ceux du cahier, qui fait foi (N-PERF-01 à 04 seulement ; son F-SRCH-03 est la recherche dans les messages privés, faite en J13, section 14). Les mesures demandées par `J8.md` sous ces numéros sont toutes ci-dessus.

## 10. Protocoles à exécuter sur le Pi et pour la comparaison avec Discord

### 10.1 Sur le Raspberry Pi 4

Rien de ceci n’a été exécuté.

1. Compiler pour `aarch64-unknown-linux-gnu` (`tools/scripts/cross-build.sh`, jamais essayé) et installer selon `docs/guide-admin.md`. `cross-build.sh` ne compile que `rcord-server`, `rcord-voice` et `rcord-cli` : ajouter `-p rcord-loadtest` pour avoir le générateur sur le Pi.
2. Sur le Pi, avec `DATABASE_URL`, `RCORD_DATA_DIR` et `RCORD_ATTACHMENT_DIR` pointés vers une base d’essai : serveur démarré, `rcord-loadtest setup --state charge.json`, serveur arrêté, `rcord-loadtest seed --state charge.json --messages 100000`, serveur redémarré. `seed` complète `charge.json` (comptes du corpus attendu) : copier ce fichier sur le poste qui lance les mesures suivantes, `rest` refusant un fichier sans corpus.
3. Depuis un autre poste du réseau local (pour ne pas charger le Pi avec le générateur) : `rcord-loadtest --api http://<pi>:8080 --url ws://<pi>:8080/gateway rest --state charge.json`, puis la diffusion à 50, 100 et 200 connexions (le serveur écoute alors sur l’adresse du réseau local, pas seulement sur `127.0.0.1`, le temps de l’essai).
4. La charge vocale, elle, doit tourner sur le Pi : en l’état, chaque client `str0m` de `rcord-loadtest voice` se lie à `127.0.0.1` et n’annonce que ce candidat, si bien qu’il ne joint qu’un SFU de la même machine ; le coût des clients s’ajoute alors à la charge mesurée du Pi. La lancer depuis un autre poste demanderait de lier les clients à une adresse du réseau local et d’annoncer `RCORD_VOICE_PUBLIC_ADDR=<ip du Pi>:<port média>`, ce que le générateur ne sait pas encore faire.
5. Mémoire : `VmRSS` et `VmHWM` de `/proc/<pid>/status` de `rcord-server` et `rcord-voice`, chaque seconde ; processeur : `pidstat -u -p <pid> 1` (paquet `sysstat`) ou les champs `utime` et `stime` de `/proc/<pid>/stat`.
6. Bancs : `cargo bench -p rcord-voice --bench srtp_pipeline` et `cargo bench -p rcord-db --bench history_search` compilés sur le Pi ou pour lui.
7. Redémarrage : couper l’alimentation, chronométrer jusqu’à la première réponse de `https://<domaine>/health`.

### 10.2 Comparaison avec Discord

Elle exige un compte Discord, deux PC et un vrai réseau ; elle n’a pas été faite et aucun chiffre de Discord ne figure ici. Protocole du cahier (section 10) :

- mêmes deux PC, même réseau, même casque, même micro, réglages audio identiques ; 20 mesures par configuration ; publier la médiane et l’écart ;
- latence bouche-à-oreille : enregistrer en même temps le micro de l’émetteur et la sortie du récepteur (par exemple la sortie ramenée sur une seconde entrée), puis mesurer le décalage dans Audacity (`tools/scripts/bench-latency.sh` ne fait que rappeler cette marche à suivre) ; cible ≤ 80 ms en réseau local (Ethernet, 2 clients, Opus 20 ms), ≤ 120 ms par Internet si le RTT client-serveur est ≤ 40 ms ;
- réseau dégradé : sur le Pi, `tools/scripts/netem.sh <interface>` (jamais exécuté) ajoute 30 ms de délai, 10 ms de gigue et 1 % de perte par `tc netem` ; refaire les mesures ;
- partage d’écran : 720p30 puis 1080p30, 5 spectateurs, relever débit, cadence et pertes visibles dans les deux applications.

## 11. Journaux bruts

Hors du dépôt, dans le dossier de travail de la nuit (`scratchpad\J8`) :

- `runs\m1\` : campagne de référence — `events.txt` (déroulé horodaté), `phases.csv`, `samples.csv` (échantillons `Get-Process`), `resources.json` (synthèse par phase), `summaries.json` (lignes `summary` de chaque commande), `logs\setup.log`, `seed.log`, `rest.log`, `gateway-50.log`, `gateway-100.log`, `gateway-200.log`, `voice-6.log`, `voice-10.log` et les sorties du serveur et du SFU ;
- `runs\m2\` : seconde campagne, identique, machine au repos (section 2.3), mêmes fichiers ;
- `runs\trial\` : essai réduit des scripts avant la campagne (2 000 messages, phases courtes), non retenu ;
- `runs\startup\` : bases copiées pour la mesure du démarrage du serveur ;
- `logs\bench-voice.log` (`rtp_router`), `logs\bench-srtp.log` (`srtp_pipeline`, relancé après un blocage 4551 de son exécutable), `logs\bench-db.log` (`history_search`) ;
- `logs\bundle.json` (tailles de `dist/`), `logs\vite-build.log`, `logs\smoke-1.log` et `logs\smoke-2.log` (test de fumée), `chrome\run\measures.json` (mesures du dernier passage du test de fumée).

Les rapports de Criterion restent dans `target/criterion`, hors du suivi de Git.

## 12. Passe de finition : recherche corrigée et campagne `m3`

Mesures du 12 novembre 2026 après-midi, même poste, mêmes outils, exécutables `release` de l’arbre final de la passe de finition, machine au repos (aucune compilation ni navigateur piloté pendant la campagne).

### 12.1 Ce qui ralentissait la recherche

La requête de J8 n’était pas la cause principale des 450 ms. `Db::connect` exécutait `PRAGMA temp_store = MEMORY` une seule fois : le réglage ne valait que pour une des huit connexions du pool. Sur cette connexion, et parfois sur d’autres, le cache de pages par défaut de SQLite (2 Mo) ne suffisait plus pendant la jointure entre l’index plein texte et la table des messages : chaque ligne relisait le fichier. Sonde hors dépôt sur la base de la campagne `m1` (SQLite 3.46 embarqué, une connexion à la fois, mêmes instructions) :

| Instruction, terme `projet` (50 000 lignes) | Connexion ordinaire | Connexion ralentie |
| --- | --- | --- |
| comptage | 22 ms | 154 à 173 ms |
| page triée par pertinence | 50 ms | 396 à 411 ms |
| même comptage sans jointure (index seul) | 2,4 ms | 2 à 3 ms |

Un cache de 16 Mo ou la lecture par projection mémoire supprime le ralentissement sur toutes les connexions (comptage à 15 à 17 ms partout). Le serveur alternant entre les connexions, une requête sur deux ou trois tombait sur la connexion lente : d’où un 95e centile au double de la médiane.

### 12.2 Corrections

- `crates/rcord-db/src/pool.rs` : `temp_store` revient à sa valeur par défaut ; `wal_autocheckpoint = 1000` et `mmap_size = 134217728` (128 Mio) sont posés par les options de connexion, donc sur les huit connexions.
- `crates/rcord-db/src/repos/search.rs` : le tri par date se fait sur `messages_fts.rowid` (égal à l’identifiant du message), ce qui laisse FTS5 parcourir son index dans l’ordre et s’arrêter une fois la page remplie ; le comptage et la page partent en parallèle sur deux connexions. Le tri par pertinence garde `ORDER BY relevance, id DESC` et calcule toujours le score des 50 000 lignes.
- Résultats inchangés : `search_tests` compare l’ancienne et la nouvelle requête sur 360 combinaisons (six expressions, cinq ensembles de salons dont une seconde guilde, deux tris, six fenêtres dont des décalages), avec des égalités de score, un message supprimé, un déplacé et un modifié : mêmes totaux, mêmes identifiants, même ordre, mêmes scores.

Écartés après mesure sur la même base : un index couvrant `(id, channel_id)` (comptage à 14 ms au lieu de 20, contre une écriture d’index de plus par message), un parcours unique par CTE matérialisée (61 ms au lieu de 68 pour comptage et page, avec une table temporaire de 50 000 lignes), un jeton de salon indexé dans FTS5 (il changerait tous les scores bm25).

### 12.3 Routes REST, campagne `m3`

`rcord-loadtest rest --state <fichier>` sur 100 000 messages en 10 salons, insérés par `seed` en 30,3 s ; fichiers de la base après l’insertion : 41 689 088 octets. Chaque `total` a été comparé au compte écrit par `seed` (aucune anomalie).

| Requête | n | p50 | p95 | p99 | max |
| --- | --- | --- | --- | --- | --- |
| dernière page de 50 d’un salon de 10 000 | 300 | 1,526 ms | 7,075 ms | 7,348 ms | 7,496 ms |
| défilement par `before` jusqu’au début | 201 | 1,685 ms | 5,665 ms | 6,019 ms | 20,181 ms |
| `POST /channels/{id}/messages` | 200 | 1,791 ms | 3,117 ms | 7,845 ms | 8,773 ms |
| recherche `zircon` (100 résultats, 0,1 %), pertinence | 200 | 1,685 ms | 6,085 ms | 7,782 ms | 17,961 ms |
| recherche `lanterne` (1 000, 1 %), pertinence | 200 | 3,335 ms | 7,400 ms | 22,990 ms | 43,163 ms |
| recherche `cerise` (10 000, 10 %), pertinence | 200 | 12,228 ms | 19,337 ms | 24,047 ms | 26,194 ms |
| recherche `projet` (50 000, 50 %), pertinence | 200 | 44,367 ms | 48,140 ms | 49,883 ms | 62,427 ms |
| recherche `projet` (50 000), plus récents d’abord | 200 | 18,276 ms | 19,808 ms | 20,682 ms | 24,516 ms |
| recherche `projet lanterne` (1 000, deux termes), pertinence | 200 | 6,681 ms | 8,400 ms | 9,363 ms | 9,500 ms |

Pendant cette phase (169,1 s contre 268,9 s en J8), `rcord-server` a consommé 14,73 % d’un fil (44,16 % en J8). Son working set est monté à 78,1 Mio pour 7,6 Mio de mémoire privée au plus : l’écart est fait de pages du fichier de la base projetées par `mmap`, que le système peut reprendre. Les lectures d’historique restent bimodales (p50 vers 1,5 ms, p95 vers 7 ms) comme en J8 ; cette passe n’en a pas cherché la cause.

### 12.4 Banc Criterion `history_search`

`cargo bench -p rcord-db --bench history_search`, même corpus que la section 7.

| Mesure | J8 | Passe de finition |
| --- | --- | --- |
| page de 50, la plus récente | 123,92 µs | 130,37 µs [129,39 ; 131,52] |
| page de 50 avant le milieu | 124,98 µs | 130,52 µs [129,29 ; 132,18] |
| fenêtre de 50 autour du milieu | 391,28 µs | 402,38 µs [399,61 ; 405,49] |
| recherche `zircon` (100 résultats) | 512,14 µs | 256,06 µs [255,09 ; 256,99] |
| recherche `lanterne` (1 000) | 8,3366 ms | 1,2477 ms [1,2382 ; 1,2582] |
| recherche `cerise` (10 000) | 50,266 ms | 13,444 ms [13,285 ; 13,619] |
| recherche `projet` (50 000), pertinence | 213,94 ms | 56,556 ms [55,342 ; 57,809] |
| recherche `projet` (50 000), date | 213,70 ms | 13,523 ms [13,354 ; 13,705] |
| `messages::create` à côté de 100 000 messages | 349,42 µs | 428,02 µs [422,84 ; 433,18] |

**Les écritures sont plus lentes avec la projection mémoire.** Test A/B du même banc sur le même arbre : `messages::create` à 436,56 µs [430,79 ; 442,40] avec `mmap_size` à 128 Mio, contre 372,94 µs [367,46 ; 378,61] puis 346,24 µs [335,89 ; 362,00] avec `mmap_size` à 0. La campagne `m3` le montre aussi : la livraison par le gateway et le `POST` y sont de 20 à 35 % au-dessus de `m1` et `m2` (par exemple 3,2 ms au p95 à 100 connexions, contre 2,3 et 2,6 ms). Les cibles d’écriture restent tenues avec une marge de plus d’un facteur dix (50 ms visés pour la livraison) ; c’est le prix accepté pour des recherches quatre à neuf fois plus rapides et sans connexion lente.

### 12.5 Mémoire, paquet, binaires, test de fumée

- Mémoire de `rcord-server` (working set / privée, maximum par phase) : repos sur base neuve 11,7 / 4,2 Mio ; repos sur 100 000 messages 11,1 / 3,9 Mio ; phase REST 78,1 / 7,6 Mio ; 200 connexions 115,5 / 109,6 Mio ; repos après la charge 79,2 / 73,5 Mio. `rcord-voice` : 14,5 / 7,7 Mio à 10 participants. Somme des maxima : 130,0 Mio.
- Paquet de production (`npx vite build`, 199 modules) : JavaScript 476 958 o bruts (465,78 Kio), 151 560 o en gzip niveau 6 (148,01 Kio), 151 353 o au niveau 9, 126 128 o en brotli (123,17 Kio) ; feuille de style 102 291 o bruts, 14 637 o en gzip niveau 6 (14,29 Kio), 12 216 o en brotli ; `index.html` 401 o.
- Binaires `release` : `rcord-server.exe` 11 767 808 o, `rcord-voice.exe` 7 062 016 o, `rcord-cli.exe` 9 206 272 o, `rcord-loadtest.exe` 13 499 904 o, `rcord-desktop.exe` 3 745 280 o.
- Test de fumée de J8 rejoué sur l’arbre final (18 contrôles sur 18) : démarrage à froid connecté, médiane 258,8 ms et maximum 260,5 ms sur 5 essais (228,0 ms en J8, avec un paquet plus petit de 22 791 octets) ; écran de connexion, médiane 221,4 ms ; salon de 10 000 messages ouvert en 33,8 ms, rouvert en 17,3 ms, page précédente en 21,6 ms ; message d’un navigateur à l’autre en 4 à 6 ms, médiane 4 ms.
- Le démarrage du serveur jusqu’à `/health` n’a pas été remesuré.

Journaux bruts : `scratchpad\J8\runs\m3\` (mêmes fichiers que `m1`), `scratchpad\gate\logs\final\` (scénarios Chrome), rapports Criterion dans `target/criterion`.

## 13. Relais média et refonte de l’interface (13 novembre 2026, branche `refonte-ui`)

Mesures relevées sur le poste Windows, dans Chrome sans interface, par les scénarios de l’orchestrateur sur l’arbre commité `200a1fd`. Aucune n’a été faite sur le Pi, entre deux machines ni à travers un vrai tunnel.

### 13.1 Paquet de l’interface

`npx vite build` sur une copie hors dépôt (217 modules), octets lus dans `dist/` et compressés par Node 24.12.0 comme en section 12.5 :

| Fichier | Brut | gzip niveau 6 | gzip niveau 9 | brotli qualité 11 |
| --- | --- | --- | --- | --- |
| `index-*.js` (chargé au démarrage) | 424 713 o | 135 835 o (132,65 Kio) | 135 664 o | 114 680 o (111,99 Kio) |
| `index-*.css` | 120 414 o | 18 746 o | 18 575 o | 15 662 o |
| `AccountSettings-*.js` (à la demande) | 37 653 o | 13 392 o | 13 381 o | 11 769 o |
| `AdminPanel-*.js` (à la demande) | 32 835 o | 10 174 o | 10 158 o | 8 917 o |
| `session-*.js` (relais, à la demande) | 22 626 o | 7 229 o | 7 223 o | 6 555 o |
| `GuildSettings-*.js` (à la demande) | 22 580 o | 8 114 o | 8 112 o | 7 118 o |
| `RoleManager-*.js` (à la demande) | 8 320 o | 3 443 o | 3 443 o | 3 058 o |
| `ChannelPermissions-*.js` (à la demande) | 8 263 o | 3 409 o | 3 407 o | 3 026 o |
| `capture-worklet-*.js` (relais) | 1 593 o | 575 o | 575 o | 470 o |
| Tout le JavaScript | 558 583 o | 182 171 o (177,90 Kio) | 181 963 o | 155 593 o |
| Toutes les feuilles de style | 145 045 o | 24 665 o | 24 477 o | 20 604 o |

Le JavaScript chargé au démarrage passe de 476 958 à 424 713 octets bruts (151 560 à 135 835 en gzip) : cinq écrans et le relais sont chargés à la demande, préchargés 1,2 s après la connexion. Même en comptant tous les blocs, le JavaScript compressé reste sous les 500 Kio de N-PERF-01.

### 13.2 Relais média par WebSocket

Scénario du relais, deux passages de 274 s chacun (89 contrôles sur 89 à chaque fois), exécutables release, UDP vers le SFU coupé par redirection vers un port mort :

| Mesure | Passage 1 | Passage 2 |
| --- | --- | --- |
| Jonction d’un salon vocal d’un clic, jusqu’à « connectée » | 838 ms | 803 ms |
| Bascule de Bob en « relay » après le clic (délai de grâce de 4 s compris) | 4 199 ms | 4 636 ms |
| Audio relayé, dans chaque sens, en 3 s | 150 trames, 150 tampons joués | 150 trames, 150 tampons joués |
| Écran d’Alice reçu par Bob en relais (mode SFU) | 1280 × 720, 16 i/s, 408 kbit/s | 1280 × 720, 15 i/s, 354 kbit/s |
| Envoi de Bob, en relais, regardé par Alice en WebRTC (statistiques du dock, une seule couche) | 15 i/s, 345 kbit/s | 15 i/s, 342 kbit/s |
| Encodeur d’Alice pendant la mesure | 78 images, 1 clé (4 922 o), 0 sautée | 77 images, 1 clé (4 803 o), 0 sautée |
| Endurance sans UDP | 194 s, 9 relevés sur 9 en relais, audio et vidéo encore reçus | 194 s, 9 sur 9 |
| Écran de Dave reçu par Erin (salon en pair-à-pair) | 1280 × 720, 15 i/s, 351 kbit/s | 1280 × 720, 16 i/s, 361 kbit/s |
| Envoi de Dave | 15 i/s, 373 kbit/s ; 67 images, 1 clé (4 922 o), 0 sautée | 15 i/s, 362 kbit/s ; 67 images, 1 clé (4 922 o), 0 sautée |

Le débit vidéo dépend de la source factice de Chrome (une mire presque fixe) : il ne dit rien d’un vrai écran. La charge du relais sur le processeur et la mémoire de `rcord-server` n’a pas été mesurée.

### 13.3 Test de fumée de J8 rejoué

18 contrôles sur 18 : démarrage à froid connecté, médiane 261 ms sur 5 essais (246 à 296 ms ; 258,8 ms à la passe de finition) ; écran de connexion 182 à 204 ms ; salon de 10 000 messages ouvert en 41 ms, rouvert en 19 ms, page précédente en 31 ms ; message d’un navigateur à l’autre en 4 à 7 ms, médiane 4 ms ; 156 182 octets transférés au démarrage.

## 14. Recherche dans les messages privés (J13, 17 novembre 2026)

Banc `history_search` de `rcord-db` lancé par `cargo bench -p rcord-db --bench history_search -- dm_search` (profil `bench`, base SQLite sur fichier temporaire, même réglage `mmap` que le serveur) : 100 000 messages de salon et 100 000 messages privés répartis entre 2 000 conversations de deux personnes, le terme `projet` présent dans la moitié des messages, trois appelants dans 3, 50 et 400 conversations (environ 150, 2 500 et 20 000 messages à eux). Avant de mesurer, le banc vérifie que chaque appelant compte exactement ses correspondances. La fonction mesurée est `search::dm_messages` seule (comptage et page de 25 en parallèle), sans HTTP ni hydratation, contrairement aux chiffres de la campagne `m3` des salons ; 200 requêtes chronométrées une à une par cas, puis Criterion.

| Appelant | Tri | p50 | p95 | Criterion (moyenne) |
| --- | --- | --- | --- | --- |
| 3 conversations | pertinence | 4,90 ms | 5,54 ms | 4,09 ms |
| 3 conversations | date | 4,95 ms | 5,66 ms | 4,36 ms |
| 50 conversations | pertinence | 9,17 ms | 10,01 ms | 7,99 ms |
| 50 conversations | date | 6,28 ms | 7,44 ms | 6,19 ms |
| 400 conversations | pertinence | 27,24 ms | **32,99 ms** | 27,78 ms |
| 400 conversations | date | 12,49 ms | 13,79 ms | 15,77 ms |

L’objectif de la consigne de J13, 20 ms au p95, est tenu partout sauf dans un cas : le tri par pertinence pour un appelant de 400 conversations (10 000 correspondances à lui), à 33,0 ms. La cible du cahier (N-PERF-03, 200 ms au p95) est tenue dans tous les cas. Rien n’est mesuré sur le Pi.

Choix de la requête, fait avant d’écrire le code sur un prototype Python (`sqlite3` 3.49, base en mémoire, même corpus) : avec `dm_id` en colonne non indexée et un simple filtre par jointure, comptage et page parcourent toutes les correspondances de l’instance (10,8 / 5,2 / 12,1 ms au p95 pour 3 conversations : comptage, date, pertinence) ; avec `dm_id` indexé et la liste des conversations poussée dans `MATCH`, 1,7 / 1,8 / 3,5 ms pour 3 conversations et 3,3 / 2,6 / 7,8 ms pour 50, mais 28 / 8,6 / 80 ms pour 400 (la disjonction de 400 termes coûte plus que la jointure : 11 / 1,5 / 20 ms). D’où la forme retenue : liste dans `MATCH` jusqu’à 64 conversations (`DM_SCOPE_TERMS`), jointure seule au-delà, et la jointure sur `dm_recipients` toujours présente comme contrôle d’accès.

