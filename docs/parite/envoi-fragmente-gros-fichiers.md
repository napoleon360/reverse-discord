# Parité Discord — Envoi de gros fichiers, fragmenté et avec reprise (J59a)

Référence relevée avant le code du jalon J59a (recherches du 19 décembre 2026), fiche rédigée à la clôture du jalon. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `support.discord.com/hc/en-us/articles/25444343291031` (FAQ « File Attachments », lecture directe refusée, 403 ; contenu vu par les extraits de recherche) : limite gratuite portée à 20 Mo en août 2026 (10 Mo auparavant), 50 Mo avec Nitro Basic, jusqu’à 1 Go avec Nitro ; limites présentées comme en cours d’expérimentation ; la limite vaut par fichier.
- `support.discord.com/hc/en-us/articles/33694251638295` (« Discord Account Caps, Server Caps, and More », extraits de recherche) : tableau plus ancien, 10 Mo de base, 50 Mo Nitro Basic, 500 Mo Nitro.
- `discord.com/blog/nitros-biggest-year-yet-a-look-back-at-2026` (extraits de recherche) : la limite de Nitro doublée de 500 Mo à 1 Go en 2026.
- `docs.discord.com/developers/reference` (« Uploading Files ») : envoi en `multipart/form-data` avec le message ; limite par défaut de 20 Mio, plus haute selon Nitro ou le niveau de boost du serveur ; aucune route publique d’envoi par morceaux ni de reprise.
- `discord.com/blog/meet-dave-e2ee-for-audio-video` et `discord.com/blog/every-voice-and-video-call-on-discord-is-now-end-to-end-encrypted` : le chiffrement de bout en bout de Discord (DAVE) couvre l’audio et la vidéo des appels, pas les messages ni les fichiers.
- Aucune compression vidéo côté client ni reprise d’un envoi interrompu n’est documentée par Discord à la date du jalon : ces lignes décrivent ce que rcord ajoute, avec la raison de l’ajout.

## 1. Points d’entrée

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Bouton « + » du compositeur, puis « Envoyer un fichier » | bouton trombone « Joindre un fichier », dont l’infobulle donne la taille maximale (« jusqu’à 200 Mio ») | adapté à rcord : les actions du compositeur sont en ligne, sans menu « + » sur ordinateur |
| 1.2 | Glisser-déposer sur la conversation | glisser-déposer sur la conversation ou le compositeur, même chemin que le bouton | identique |
| 1.3 | Coller un fichier | coller un fichier dans le compositeur, même chemin | identique |
| 1.4 | Plusieurs fichiers d’un coup, 10 par message | plusieurs fichiers d’un coup, 10 par message ; les gros fichiers passent en file, deux transferts actifs à la fois | identique |

## 2. Limites

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | 20 Mo par fichier sans abonnement depuis août 2026 (10 Mo avant) | 10 Mio par fichier par défaut (réglage d’administration inchangé depuis J2) | adapté à rcord : une instance sur Raspberry Pi garde le défaut prudent de 10 Mio ; l’administrateur le relève jusqu’au plafond de l’hébergeur |
| 2.2 | 50 Mo (Nitro Basic) ou 1 Go (Nitro) selon l’abonnement, plus selon le boost du serveur | réglage d’administration jusqu’à 500 Mio, borné par le plafond de l’hébergeur `RCORD_MAX_UPLOAD_MB` (50 Mio par défaut) ; le Panneau Admin affiche ce plafond sous le champ | adapté à rcord : pas d’abonnement, l’hébergeur choisit selon son disque et sa bande passante |
| 2.3 | Limite par fichier | limite par fichier, plus les quotas de stockage du compte et de l’instance, réservés dès l’ouverture d’un envoi | adapté à rcord : instance auto-hébergée, le disque est fini |
| 2.4 | Refus au-delà de la limite, fenêtre qui propose Nitro | refus immédiat dans la liste des pièces jointes (« Fichier trop volumineux (200 Mio au maximum) », « Espace de stockage insuffisant : il reste … pour vos fichiers. ») avant tout envoi d’octets ; la ligne « Jusqu’à … par fichier · … d’espace restant » s’affiche au-dessus des pièces jointes | adapté à rcord : pas d’offre payante à proposer |
| 2.5 | — | 10 envois fragmentés en cours par compte (`40148`), 30 ouvertures par 10 minutes, 3 000 morceaux par 2 minutes | adapté à rcord : protège un petit serveur |

## 3. Envoi et suivi

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Barre de progression sur le message en attente | barre, pourcentage, débit et temps restant (« 17 % · 10,5 Mio/s · 9 s restantes ») ; « Préparation… » pendant le calcul de l’empreinte | adapté à rcord : plus de détail, utile pour des fichiers de plusieurs centaines de Mio |
| 3.2 | Croix pour annuler l’envoi | « Annuler l’envoi » : la session est supprimée sur le serveur et le quota rendu | identique |
| 3.3 | Pas de pause | « Mettre en pause » et « Reprendre » | adapté à rcord : un fichier de plusieurs centaines de Mio peut occuper une connexion lente pendant des minutes, la pause rend la bande passante sans perdre ce qui est déjà parti |
| 3.4 | Une coupure fait échouer l’envoi, à relancer | coupure détectée (« Connexion perdue · reprise automatique à 28 % »), relecture de la session par `GET` avec attente croissante (1 à 15 s) et à l’événement `online`, reprise aux morceaux manquants, y compris après une mise en veille ou un redémarrage du serveur (502, 503, 504 traités comme une coupure) | adapté à rcord : une instance auto-hébergée redémarre plus souvent qu’un service hébergé (mises à jour, coupure du Pi), et un gros envoi ne doit pas repartir de zéro |
| 3.5 | Un rechargement perd l’envoi | après F5, l’envoi interrompu reparaît dans le compositeur et dans le panneau Transferts ; « Choisir le fichier » : un fichier de taille ou d’empreinte différente est refusé (« … n’est pas le même fichier que celui de l’envoi interrompu. »), le bon reprend là où il s’était arrêté | adapté à rcord : même raison que 3.4 ; le fichier doit être choisi de nouveau, car une page web ne peut pas relire un fichier du disque sans geste de la personne |
| 3.6 | L’envoi continue quand on change de salon | l’envoi continue ; le panneau Transferts (initiative) le montre avec pause, reprise, annulation et « Ouvrir la conversation », qui le rend au compositeur d’origine | identique pour la continuité, adapté à rcord pour le panneau |
| 3.7 | Fichier marqué spoiler | case « Spoiler » gardée pour un gros fichier, appliquée à l’envoi du message | identique |
| 3.8 | Synchronisation entre appareils | un envoi en cours appartient à l’appareil qui le fait ; le message envoyé arrive en direct chez tous (`MESSAGE_CREATE`) | identique |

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
| 5.1 | Pas de compression côté client | compression facultative avant l’envoi, proposée seulement si WebCodecs encode le H.264 | non fait : il faut démultiplexer la source et remultiplexer un MP4 avec sa piste son, ce que le navigateur ne fournit pas ; voir section 11 |

## 6. États, accessibilité et téléphone

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | États d’envoi, d’erreur et d’annulation | file d’attente, préparation, envoi, pause, connexion perdue, finalisation, interrompu, échec (message en clair), prêt ; « Module indisponible hors ligne » si le moteur ne peut pas se charger | identique |
| 6.2 | Lecteurs d’écran | progression annoncée (`aria-live="polite"`), boutons nommés (« Mettre en pause l’envoi de … », « Reprendre … », « Annuler l’envoi de … »), barre `progress` nommée, panneau repliable avec `aria-expanded` et `aria-controls` | identique |
| 6.3 | Application mobile | à 390 px, boutons de 44 px, ligne d’envoi sur deux lignes ; le panneau Transferts s’ouvre replié en bas, juste au-dessus du compositeur, sans couvrir l’en-tête du salon, et les notifications remontent au-dessus de lui | adapté à rcord : client web adaptatif plutôt qu’application native |
| 6.5 | — (rien de documenté) | se déconnecter annule les envois fragmentés en cours et efface les noms de fichiers gardés pour la reprise | adapté à rcord : un appareil partagé ne garde pas la liste des fichiers d’une autre personne |
| 6.4 | Thèmes | six thèmes par les variables de couleur ; vérifié en sombre et en clair | identique |
