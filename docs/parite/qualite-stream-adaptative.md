# Parité — qualité adaptative des partages : simulcast du SFU, codecs, préréglages 4K et statistiques (J61a)

Sources consultées avant le code, fiche marquée à la fin du jalon. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- Go Live : `https://support.discord.com/hc/en-us/articles/360040816151-Go-Live-and-Screen-Share` (menu de qualité du stream ouvert depuis la roue de la fenêtre d’aperçu ou la flèche en appel privé ; 720p à 30 i/s pour tous, jusqu’à 4K à 60 i/s avec Nitro ; qualité non réglable depuis le navigateur).
- Technique de diffusion : `https://discord.com/blog/how-it-all-goes-live-an-overview-of-discords-streaming-technology` (VP8 et H.264 partout, HEVC et AV1 selon la plateforme ; codec négocié pour que l’émetteur et tous les spectateurs le décodent, renégocié à chaque arrivée ou départ ; encodeur matériel préféré ; adaptation à l’estimation de bande passante ; l’émetteur « ne transmet pas plus que ce que la connexion la plus lente supporte » ; relais par le serveur, vidéo envoyée seulement aux spectateurs).
- Plusieurs streams : `https://support.discord.com/hc/en-us/articles/360045784891-Video-Screenshare-Updates-Multistream-and-More`.
- Accélération matérielle (Voix et vidéo → Avancé) : `https://support.discord.com/hc/en-us/articles/360045138471` et `https://support.discord.com/hc/en-us/articles/33030151293079-Discord-Voice-Video-Streaming-Guide`.
- Codes d’erreur des streams (2001 à 2006 : vérifier le réseau, baisser la qualité) : `https://support.discord.com/hc/en-us/articles/30952914470807-Discord-Audio-and-Video-Error-Codes-Troubleshooting-Guide`.
- Aucun de ces textes ne décrit un choix de qualité côté spectateur, le simulcast, les images clés ni des statistiques montrées à l’utilisateur.

## Points d’entrée

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Choix de la résolution et des images par seconde avant de diffuser | sélecteur de partage : 720p, 1080p, 1440p, 4K, à 30 ou 60 i/s ; un préréglage hors de portée est grisé avec sa raison (« La source ne fait que 2560×1440 : 2160p n'apporterait rien. », encodeur, débit montant) | adapté à rcord : préréglage refusé avec sa raison au lieu d’être réservé à un abonnement |
| 2 | Changement de qualité pendant la diffusion | « Modifier le partage » du menu de partage ; bouton « Passer en … » du conseil de l’onglet Connexion | identique, plus le bouton du conseil (initiative) |
| 3 | Qualité non réglable depuis le navigateur | réglable dans le navigateur comme dans `rcord.exe` | adapté à rcord : le client web et le bureau partagent la même interface |
| 4 | Aucun choix de qualité côté spectateur (non décrit) | menu de qualité du lecteur : Auto, Haute, Moyenne, Économie de données, retenu par compte sur l’appareil | adapté à rcord : le simulcast le permet ; mémoire locale par compte, sans synchronisation (choix à valider) |
| 5 | Statistiques non montrées à l’utilisateur | onglet Connexion du dock vocal : par partage regardé, codec, image, couche reçue, qualité, débit, perte ; par diffusion, codec, encodeur matériel ou logiciel, couches, spectateurs par couche, cause de limitation | adapté à rcord : transparence, sans télémétrie envoyée ailleurs |

## Qualité et adaptation

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 6 | 720p à 30 i/s pour tous, 4K à 60 i/s avec Nitro | huit préréglages de 720p30 à 2160p60 pour tous, bornés par la source, l’encodeur (`mediaCapabilities.encodingInfo`) et le débit montant, retenu seulement quand l’encodeur se dit limité par la bande passante | adapté à rcord : pas d’abonnement ; la borne vient de la machine |
| 7 | Adaptation du stream entier à la connexion la plus lente | trois couches simulcast (basse 360p, moyenne 720p, haute du préréglage) ; le SFU choisit la couche de chaque spectateur selon son lien | adapté à rcord : un spectateur lent n’abaisse plus les autres |
| 8 | Estimation de bande passante WebRTC | estimation TWCC de `str0m` par spectateur, plus perte (‰) et attente (RTT au-delà du minimum) : montée prudente (3 s de lien sain, attente doublée après chaque recul, jusqu’à 8 fois), descente rapide (500 ms de congestion) | identique dans l’esprit ; règles propres à rcord |
| 9 | Pas de choix de qualité par spectateur | choix manuel prioritaire sur l’automatique, borné par les plafonds de l’instance | adapté à rcord (initiative de parité, voir 4) |
| 10 | Changement d’image sans saut (non décrit) | bascule de couche seulement sur une image clé, demandée par PLI puis FIR après 3 demandes sans réponse | adapté à rcord |
| 11 | Plafonds côté service (non décrits) | `RCORD_VOICE_LAYER_MAX_KBPS` (par couche, que le client respecte en bornant ses encodages) et `RCORD_VOICE_EGRESS_MAX_KBPS` (sortie totale répartie entre les spectateurs) : désactivée par défaut, **expérimentale, déconseillée**, car la qualité reçue par des spectateurs peut baisser sans raison visible | adapté à rcord : auto-hébergement sur Raspberry Pi |

## Codecs

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 12 | VP8 et H.264 partout, HEVC et AV1 selon la plateforme | le SFU sait accorder AV1, VP9, H.265, H.264 et VP8 dans cet ordre ; le client annonce en réception tout ce que `RTCRtpReceiver.getCapabilities` liste, mais n’envoie qu’en H.264 ou VP8 (`SIMULCAST_SEND`) : mesuré dans Chrome à travers `rcord-voice`, VP9 et AV1 n’envoient que leur couche basse (360p, 5 i/s, limitée par la bande passante) quand H.264 et VP8 envoient les trois ; un encodeur que `mediaCapabilities` dit saccadé n’est pas proposé ; VP8 reste le plancher | adapté à rcord : H.264 et VP8 comme Discord ; AV1, VP9 et H.265 à l’émission non faits (section 11) |
| 13 | Codec que l’émetteur et tous les spectateurs décodent | `agreed_codec` du SFU : premier codec de la liste que l’émetteur encode et que chaque spectateur décode | identique |
| 14 | Renégocié quand quelqu’un arrive ou part | `VOICE_CODEC_UPDATE` à l’émetteur, qui change ses préférences et renégocie ; les spectateurs suivent sur la prochaine image clé ; le meilleur codec revient au départ du dernier spectateur incapable, une fois par 30 s au plus et par vidéo (retour retenu envoyé dans les 15 s qui suivent) | adapté à rcord : un spectateur qui alterne regarder et ne plus regarder ne fait pas renégocier l’émetteur sans fin |
| 15 | H.265 seulement là où il existe | le SFU ne choisit H.265 que si l’émetteur et tous les spectateurs l’annoncent ; le client web ne l’annonce pas à l’émission (voir 12) | adapté à rcord |
| 16 | — | liste de codecs fixée pour toute la session vocale : une nouvelle offre ne la change pas | adapté à rcord : un client ne peut pas faire alterner le codec des autres |

## Encodeur

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 17 | Encodeur matériel préféré, réglage d’accélération matérielle | le navigateur choisit l’encodeur ; rcord affiche « Carte graphique (matériel) » ou « Processeur (logiciel) » d’après `powerEfficientEncoder` et `encoderImplementation` | adapté à rcord : pas de réglage, le navigateur décide |
| 18 | Baisser la qualité en cas de souci (codes 2001 à 2006) | conseil « Passer en … » quand l’encodage logiciel est limité par le processeur trois relevés de suite, ou quand aucun spectateur ne reçoit la couche haute (initiative) | adapté à rcord : conseil daté par la mesure plutôt qu’un code d’erreur |
| 19 | `contentHint` et préférence de dégradation (non décrits) | écran à 30 i/s : `text` et `maintain-resolution` ; écran à 60 i/s : `motion` et `maintain-framerate` ; caméra : `motion` et `balanced` | adapté à rcord |

## Capture native de `rcord.exe`

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 20 | 4K à 60 i/s | capture native jusqu’à 4096 px de côté ; conversion BGRA vers I420 mesurée à 5,6 ms par image 4K et mise à l’échelle 4K vers 1440p ramenée de 24,6 à 11,7 ms (résultat identique, testé) ; chaîne complète 4K60 jusqu’au spectateur non essayée | adapté à rcord : bornes mesurées, essai réel à faire |
| 21 | HDR | capture native d’un écran HDR en demi-flottants scRGB, ramenée au blanc SDR de Windows puis compressée vers SDR BT.709 par l’EETF de BT.2390 (`desktop/capture/hdr.rs`) ; 9,3 ms par image 4K sur un cœur ; un écran SDR garde la capture 8 bits | adapté à rcord : courbe appliquée canal par canal ; blanc SDR à 229 sur 255 pour un écran 200 / 1 000 nits ; non essayé sur un vrai écran HDR (section 11) |

## États

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 22 | Aucun partage | « Aucun stream regardé ni diffusé pour l'instant. » dans l’onglet Connexion | identique dans l’esprit |
| 23 | Relais injoignable | « Les mesures du relais sont momentanément indisponibles. », les mesures locales restent affichées | adapté à rcord |
| 24 | Pair-à-pair | les couches et la couche reçue ne s’affichent qu’en mode SFU ; codec, image, débit et perte restent mesurés localement | adapté à rcord |
| 25 | Téléphone | le menu de qualité et l’onglet Connexion sont les mêmes à 390 × 844 (dock dans le tiroir des membres) | identique dans l’esprit |
