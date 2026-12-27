# Parité Discord — Envoi de gros fichiers, fragmenté et avec reprise (J59a)

Référence relevée avant le code du jalon J59a (recherches du 19 décembre 2026), fiche rédigée à la clôture du jalon. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `support.discord.com/hc/en-us/articles/25444343291031` (FAQ « File Attachments », lecture directe refusée, 403 ; contenu vu par les extraits de recherche) : limite gratuite portée à 20 Mo en août 2026 (10 Mo auparavant), 50 Mo avec Nitro Basic, jusqu’à 1 Go avec Nitro ; limites présentées comme en cours d’expérimentation ; la limite vaut par fichier.
- `support.discord.com/hc/en-us/articles/33694251638295` (« Discord Account Caps, Server Caps, and More », extraits de recherche) : tableau plus ancien, 10 Mo de base, 50 Mo Nitro Basic, 500 Mo Nitro.
- `discord.com/blog/nitros-biggest-year-yet-a-look-back-at-2026` (extraits de recherche) : la limite de Nitro doublée de 500 Mo à 1 Go en 2026.
- `docs.discord.com/developers/reference` (« Uploading Files ») : envoi en `multipart/form-data` avec le message ; limite par défaut de 20 Mio, plus haute selon Nitro ou le niveau de boost du serveur ; aucune route publique d’envoi par morceaux ni de reprise.
- `discord.com/blog/meet-dave-e2ee-for-audio-video` et `discord.com/blog/every-voice-and-video-call-on-discord-is-now-end-to-end-encrypted` : le chiffrement de bout en bout de Discord (DAVE) couvre l’audio et la vidéo des appels, pas les messages ni les fichiers.
- `support.discord.com/hc/en-us/articles/360022320632` (« Spoiler Tags! », extraits de recherche) : une pièce jointe se marque comme spoiler dans l’aperçu d’envoi, par l’icône en forme d’œil, avant l’envoi du message.
- Les sources consultées ne documentent ni la progression d’un envoi, ni son annulation, ni pause, reprise après coupure ou après rechargement, ni le sort d’un envoi quand on change de salon, ni compression vidéo côté client : la colonne Discord dit alors « non documenté », et la ligne décrit ce que rcord fait, avec sa raison.

## 1. Points d’entrée

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Non documenté par les sources consultées | bouton trombone « Joindre un fichier », dont l’infobulle donne la taille maximale (« jusqu’à 200 Mio ») | adapté à rcord : entrée existante de rcord, que l’envoi fragmenté reprend telle quelle |
| 1.2 | Non documenté par les sources consultées | glisser-déposer sur la conversation ou le compositeur, même chemin que le bouton | adapté à rcord : entrée existante de rcord, que l’envoi fragmenté reprend telle quelle |
| 1.3 | Non documenté par les sources consultées | coller un fichier dans le compositeur, même chemin | adapté à rcord : entrée existante de rcord, que l’envoi fragmenté reprend telle quelle |
| 1.4 | Non documenté par les sources consultées | plusieurs fichiers d’un coup, 10 par message ; les gros fichiers passent en file, deux transferts actifs à la fois | adapté à rcord : entrée existante de rcord, que l’envoi fragmenté reprend telle quelle |

## 2. Limites

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | 20 Mo par fichier sans abonnement depuis août 2026 (10 Mo avant) | 10 Mio par fichier par défaut (réglage d’administration inchangé depuis J2) | adapté à rcord : une instance sur Raspberry Pi garde le défaut prudent de 10 Mio ; l’administrateur le relève jusqu’au plafond de l’hébergeur |
| 2.2 | 50 Mo (Nitro Basic) ou 1 Go (Nitro) selon l’abonnement, plus selon le boost du serveur | réglage d’administration jusqu’à 500 Mio, borné par le plafond de l’hébergeur `RCORD_MAX_UPLOAD_MB` (50 Mio par défaut) ; le Panneau Admin affiche ce plafond sous le champ | adapté à rcord : pas d’abonnement, l’hébergeur choisit selon son disque et sa bande passante |
| 2.3 | Limite par fichier (FAQ « File Attachments ») | limite par fichier, plus les quotas de stockage du compte et de l’instance, réservés dès l’ouverture d’un envoi | adapté à rcord : instance auto-hébergée, le disque est fini |
| 2.4 | Refus d’un fichier trop lourd ; la FAQ précise que la taille est vérifiée avant toute compression | refus immédiat dans la liste des pièces jointes (« Fichier trop volumineux (200 Mio au maximum) », « Espace de stockage insuffisant : il reste … pour vos fichiers. ») avant tout envoi d’octets ; la ligne « Jusqu’à … par fichier · … d’espace restant » s’affiche au-dessus des pièces jointes | adapté à rcord : pas d’offre payante à proposer |
| 2.5 | — | 10 envois fragmentés en cours par compte (`40148`), 30 ouvertures par 10 minutes, 3 000 morceaux par 2 minutes | adapté à rcord : protège un petit serveur |

## 3. Envoi et suivi

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Non documenté | barre, pourcentage, débit et temps restant (« 17 % · 10,5 Mio/s · 9 s restantes ») ; « Préparation… » pendant le calcul de l’empreinte | adapté à rcord : un fichier de plusieurs centaines de Mio prend des minutes, la personne doit savoir combien de temps il reste |
| 3.2 | Non documenté | « Annuler l’envoi » : la session est supprimée sur le serveur et le quota rendu | adapté à rcord : sur une instance auto-hébergée, un envoi abandonné ne doit pas garder sa place sur le disque |
| 3.3 | Non documenté | « Mettre en pause » et « Reprendre » | adapté à rcord : un fichier de plusieurs centaines de Mio peut occuper une connexion lente pendant des minutes, la pause rend la bande passante sans perdre ce qui est déjà parti |
| 3.4 | Non documenté | coupure détectée (« Connexion perdue · reprise automatique à 28 % »), relecture de la session par `GET` avec attente croissante (1 à 15 s) et à l’événement `online`, reprise aux morceaux manquants, y compris après une mise en veille ou un redémarrage du serveur (502, 503, 504 traités comme une coupure) | adapté à rcord : une instance auto-hébergée redémarre plus souvent qu’un service hébergé (mises à jour, coupure du Pi), et un gros envoi ne doit pas repartir de zéro |
| 3.5 | Non documenté | après F5, l’envoi interrompu reparaît dans le compositeur et dans le panneau Transferts ; « Choisir le fichier » : un fichier de taille ou d’empreinte différente est refusé (« … n’est pas le même fichier que celui de l’envoi interrompu. »), le bon reprend là où il s’était arrêté | adapté à rcord : même raison que 3.4 ; le fichier doit être choisi de nouveau, car une page web ne peut pas relire un fichier du disque sans geste de la personne |
| 3.6 | Non documenté | l’envoi continue quand on change de salon ; le panneau Transferts (initiative) le montre avec pause, reprise, annulation et « Ouvrir la conversation », qui le rend au compositeur d’origine | adapté à rcord : un envoi de plusieurs minutes ne doit pas bloquer la lecture des autres salons ni disparaître de la vue |
| 3.7 | Pièce jointe marquée spoiler dans l’aperçu d’envoi, avant l’envoi du message | case « Spoiler » gardée pour un gros fichier, y compris quand l’envoi continue dans un autre salon ou reprend après F5, appliquée à l’envoi du message (choix perdu dans ces deux cas à la livraison, corrigé à l’audit) | identique |
| 3.8 | Non documenté | un envoi en cours appartient à l’appareil qui le fait ; le message envoyé arrive en direct chez tous (`MESSAGE_CREATE`) | adapté à rcord : le fichier n’existe que sur l’appareil qui l’envoie, un autre appareil n’a rien à reprendre |
| 3.9 | Non documenté | deux onglets du même compte : un envoi appartient à l’onglet qui l’a lancé ; l’autre onglet ne le reprend pas, ne l’envoie pas deux fois et le dit (« Cet envoi se poursuit, ou s’est terminé, dans un autre onglet. ») ; si l’onglet se ferme, l’autre propose de reprendre | adapté à rcord : aucune règle publiée par Discord |

## 4. Fichiers chiffrés

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Pas de chiffrement de bout en bout des fichiers | dans une conversation secrète, chiffrement sur l’appareil, morceau par morceau (format RCF2 : clé aléatoire par fichier, nonce dérivé du numéro, identifiant du fichier et numéro dans les données associées, dernier enregistrement marqué) ; le serveur ne voit que le chiffré | adapté à rcord : conversations secrètes propres à rcord |
| 4.2 | — | aperçu et enregistrement déchiffrés en flux ; enregistrement direct sur le disque par la fenêtre « Enregistrer sous » du navigateur quand elle existe | adapté à rcord |
| 4.3 | — | les fichiers chiffrés d’avant J59a (format 1) restent lisibles | adapté à rcord |
| 4.4 | — | un envoi chiffré ne reprend pas après F5 : la clé du fichier ne quitte jamais la mémoire de l’onglet ; la session abandonnée expire au bout de 2 heures et rend son quota | adapté à rcord : garder la clé sur le disque affaiblirait le chiffrement |

## 5. Compression vidéo

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Non documenté pour la vidéo ; la FAQ mentionne seulement une compression faite après le contrôle de taille | compression facultative avant l’envoi, proposée seulement si WebCodecs encode le H.264 | non fait : il faut démultiplexer la source et remultiplexer un MP4 avec sa piste son, ce que le navigateur ne fournit pas ; voir section 11 |

## 6. États, accessibilité et téléphone

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Non documenté pour l’envoi de fichiers | file d’attente, préparation, envoi, pause, connexion perdue, finalisation, interrompu, échec (message en clair), prêt ; « Module indisponible hors ligne » si le moteur ne peut pas se charger | adapté à rcord : états et noms accessibles exigés par le standard d’interface de rcord |
| 6.2 | Non documenté pour l’envoi de fichiers | progression annoncée (`aria-live="polite"`), boutons nommés (« Mettre en pause l’envoi de … », « Reprendre … », « Annuler l’envoi de … »), barre `progress` nommée, panneau repliable avec `aria-expanded` et `aria-controls` | adapté à rcord : états et noms accessibles exigés par le standard d’interface de rcord |
| 6.3 | Application mobile | à 390 px, boutons de 44 px, ligne d’envoi sur deux lignes ; le panneau Transferts s’ouvre replié en bas, juste au-dessus du compositeur, sans couvrir l’en-tête du salon, et les notifications remontent au-dessus de lui | adapté à rcord : client web adaptatif plutôt qu’application native |
| 6.4 | Thèmes de l’application (non vérifié dans la documentation de Discord pendant ce jalon) | six thèmes par les variables de couleur ; vérifié en sombre et en clair | adapté à rcord : six thèmes ; vérifié en sombre et en clair |
| 6.5 | — (rien de documenté) | se déconnecter annule les envois fragmentés en cours et efface la liste de reprise (identifiant de session, lieu, serveur, choix Spoiler ; aucun nom de fichier) | adapté à rcord : un appareil partagé ne garde pas les envois d’une autre personne |
