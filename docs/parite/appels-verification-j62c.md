# Parité — vérification des appels chiffrés et relais de secours (J62c)

Sources consultées avant le code, fiche marquée à la fin du jalon. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`). Les trames et le réglage des appels sont décrits dans `appels-chiffres-j62b.md`, l’accord de clés dans `voix-groupe-mls-j62a.md`.

## Sources consultées (27 décembre 2026)

- `https://support.discord.com/hc/en-us/articles/25968222946071-End-to-End-Encryption-for-Audio-and-Video` (onglet « Privacy », code de l’appel, « View Verification Code », « Mark as Verified », codes persistants). La page refuse la lecture directe : elle a été lue par les extraits du moteur de recherche.
- `https://daveprotocol.com/` (code affichable de 30 chiffres en 6 groupes de 5 tiré de l’authentificateur d’époque, empreinte par paire de 45 chiffres, 5 octets par groupe modulo 100 000, clés d’identité d’un appel ou gardées).
- `https://discord.com/blog/meet-dave-e2ee-for-audio-video` (transitions, comparaison en dehors de Discord).

## Code de l’appel

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Détails de la voix, onglet « Privacy », en bas à gauche | détails de la connexion vocale, onglet « Confidentialité » | identique |
| 2 | Téléphone : nom du salon, puis cadenas | le même onglet, depuis la barre vocale du tiroir | adapté à rcord : une seule vue pour tous les écrans |
| 3 | « Voice Privacy Code » : 30 chiffres, 6 groupes de 5 | « Code de l’appel », même format, avec un bouton « Copier » | identique |
| 4 | Le code change à chaque arrivée et à chaque départ, à comparer entre tous en même temps | dit sous le code | identique |
| 5 | À comparer en dehors de Discord | « de vive voix, ailleurs que dans rcord : en personne ou au téléphone », avec ce que la comparaison ne prouve pas : une personne en trop ne change pas le code entre les participants, il faut compter la liste et comparer les empreintes | identique |
| 6 | Cadenas vert affiché pendant tout l’appel | code, empreintes et vert retirés pendant un échec, une bascule de clé ou un envoi suspendu | adapté à rcord : rien n’est montré qui ne corresponde pas à la clé en service |

## Participants

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 7 | « View Verification Code » sur une personne : 45 chiffres propres à chaque paire | une empreinte de 30 chiffres par participant, la même sur tous les appareils, dans la liste de ceux qui ont les clés | adapté à rcord : une seule liste à lire à voix haute pour tout l’appel |
| 8 | Liste des personnes vérifiées | liste donnée par le groupe chiffré, jamais par le serveur ; une présence absente du salon, un compte présent deux fois et un nom porté par deux comptes sont signalés, le vert disparaît si un compte est présent deux fois | adapté à rcord : le serveur annonce les participants, il ne doit pas être cru sur parole |
| 9 | « Mark as Verified » et icône à côté du nom | non proposé | non fait : les clés sont tirées à chaque entrée, une marque ne vaudrait que jusqu’au prochain départ |
| 10 | Codes persistants, réglage facultatif des deux côtés | non proposé ; l’interface dit que l’empreinte vaut pour cette entrée dans l’appel | non fait : demande une clé gardée sur l’appareil et une façon de la révoquer |
| 11 | Lien à partager pour comparer | non proposé | non fait : même raison |

## Entrée dans un appel

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 12 | Tous les appels sont chiffrés, un appel en clair n’existe plus | l’appareil retient les salons et conversations vus chiffrés ; s’ils sont annoncés non chiffrés, rien n’est envoyé avant une explication lue et un choix | adapté à rcord : les deux états existent |

## Transport

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 13 | Voix, caméra et partage d’écran chiffrés par le serveur vocal | mêmes médias, par le serveur vocal et par le relais WebSocket de secours, avec les mêmes trames et les mêmes clés | adapté à rcord : Discord n’a pas de relais WebSocket |
| 14 | Appel direct entre deux personnes : même chiffrement | voix de pair à pair ; caméra et partage d’écran par le relais WebSocket, chiffrés | adapté à rcord : le pair-à-pair de rcord ne porte pas la vidéo |
| 15 | Transition annoncée puis exécutée par le serveur (`PREPARE_TRANSITION`, `EXECUTE_TRANSITION`) | changement de clé décidé par chaque appareil après 500 ms, sans annonce | adapté à rcord : les mesures à l’arrivée et au départ restent au niveau du témoin en clair |

## États et accessibilité

| # | Fonction | rcord | Marque |
| --- | --- | --- | --- |
| 16 | Attente, seul dans l’appel, échec, hors ligne | chaque état a son texte ; aucun code n’est affiché tant que l’envoi n’a pas repris | adapté à rcord : même raison que la ligne 6 |
| 17 | Lecteur d’écran | chaque bloc est lu chiffre par chiffre | identique |
| 18 | Thèmes et extensions pendant la lecture du code | suspendus tant que le code est affiché, comme sur les autres écrans protégés de rcord | adapté à rcord : une extension pourrait sinon changer les chiffres affichés |
| 19 | Mode streamer | le code et les empreintes restent affichés | adapté à rcord : ils ne sont pas secrets, un tiers qui les lit n’entend rien ; les sources lues ne disent pas ce que fait Discord |
| 20 | Contenu laissé au serveur | liste « Ce que le serveur voit encore » dans l’onglet « Confidentialité » | adapté à rcord : fonctions propres à rcord, tableau complet dans `voice-e2ee.md` |
