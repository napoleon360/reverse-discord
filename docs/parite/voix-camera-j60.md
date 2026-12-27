# Parité — suppression de bruit, atténuation, arrière-plans de caméra, statut vocal et périphériques (J60)

Sources consultées avant le code, fiche rédigée et marquée à la fin du jalon. Références : Krisp et la suppression de bruit de Discord, l’atténuation de Voix & Vidéo, les arrière-plans vidéo, le statut de salon vocal. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 9 ou 11 d’`ETAT_PROJET.md`).

## Sources consultées

- Krisp : `https://support.discord.com/hc/en-us/articles/360040843952` (FAQ Krisp : suppression de bruit par IA, réglage dans Voix & Vidéo et dans le menu du micro de l’appel) ; fils de la communauté `https://support.discord.com/hc/en-us/community/posts/360070488111--Krisp-Adjusting-noise-cancellation` et `https://support.discord.com/hc/nl/community/posts/360068215531-Krisp-Noise-suppression`.
- Atténuation : `https://support.discord.com/hc/en-us/articles/206342888-How-do-I-stop-Discord-from-lowering-my-volume-when-someone-else-is-talking` (curseur d’atténuation de Voix & Vidéo, 0 % pour la couper) ; demandes de la communauté `https://support.discord.com/hc/en-us/community/posts/360053085373-Smooth-Attenuation` (variation brusque) et `https://support.discord.com/hc/en-us/community/posts/360041871812-Attenuation-source-selection`.
- Arrière-plans vidéo : `https://support.discord.com/hc/articles/4413490191127` (flou, fonds proposés, image personnelle avec Nitro, aperçu dans Voix & Vidéo et depuis la caméra de l’appel) ; fils `https://support.discord.com/hc/en-us/community/posts/1500000658142-Ability-to-blur-video-background` et `https://support.discord.com/hc/en-us/community/posts/4408179800599-Why-cant-i-do-discord-virtuial-backrounds`.
- Statut de salon vocal : `https://support.discord.com/hc/en-us/articles/19583625604887` (texte et emoji sous le salon, posé par une personne connectée qui en a le droit, effacé quand le salon se vide) ; fils `https://support.discord.com/hc/en-us/community/posts/16262860634647-Voice-Channel-Status-Permissions-Beta-Feature` et `https://support.discord.com/hc/nl/community/posts/1500000430241-Voice-Channel-Permission-Updates`.

## Suppression de bruit

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Krisp : réduction de bruit par réseau de neurones | mode « IA locale (RNNoise) » : `nnnoiseless` compilé en WebAssembly (`crates/rcord-denoise-wasm`, 484 576 octets), exécuté dans l’`AudioWorklet`, aucune donnée hors de l’appareil | adapté à rcord : modèle libre et local au lieu d’un service propriétaire |
| 2 | Choix du mode dans Voix & Vidéo | quatre modes : Désactivé, Standard du navigateur, Avancé (filtre léger), IA locale | adapté à rcord : le filtre spectral de J39 reste proposé et sert de repli |
| 3 | Bascule rapide depuis le micro de l’appel | interrupteur de suppression de bruit du menu audio du dock, allumé pour les modes Standard, Avancé et IA | identique |
| 4 | Krisp indisponible sur certains appareils | si le module est refusé ou échoue : filtre spectral et ligne « L’IA locale n’a pas pu démarrer sur cet appareil… » | adapté à rcord : repli annoncé au lieu d’une option grisée |
| 5 | Aucun indicateur de latence | latence ajoutée affichée (19,3 ms) dans le test du micro et dans l’onglet Connexion du dock | adapté à rcord : transparence |
| 6 | Test du micro | jauge d’activité vocale après filtrage pendant le test, et comparaison avant et après sur 5 s (initiative) | adapté à rcord |
| 7 | Bruit blanc large bande | RNNoise le réduit peu (−1,4 à −2,9 dB mesurés) ; souffle et ventilateur réduits davantage | non fait : limite du modèle, section 9 |

## Atténuation des autres applications

Fonction désactivée par défaut et marquée « Expérimental » dans les réglages : elle touche le volume d’autres programmes et n’a pas été essayée avec de vraies applications (limites à la ligne 12).

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 8 | Curseur d’atténuation de 0 à 100 % | curseur « Niveau d'atténuation » de 0 à 100 % par pas de 5 % | identique |
| 9 | Baisse quand d’autres parlent (comportement décrit par la page d’aide ; intitulé exact de l’option non trouvé dans une page officielle) | interrupteur « Baisser les autres applications quand quelqu'un parle » | identique |
| 10 | Baisse quand je parle (option citée par des fils de la communauté, non confirmée par une page officielle) | interrupteur « Baisser aussi quand vous parlez » | adapté à rcord : option non confirmée chez Discord, proposée et décochée par défaut |
| 11 | Variation brusque (plainte de la communauté) | descente en 180 ms, remontée en 700 ms | adapté à rcord |
| 12 | Volumes rendus à la fin | volumes d’origine écrits sur disque avant toute baisse, rendus à la fin de l’appel, à la fermeture et au démarrage qui suit un plantage ; un volume changé à la main pendant l’atténuation est gardé. Depuis le 27 décembre 2026, le relevé se fait par application et non par fenêtre, parce que Windows retient un volume par application : une fenêtre ouverte pendant une baisse, ou juste après, retrouve le volume d’origine. Essayé sur le vrai mélangeur de Windows avec de petits programmes d’essai (17 situations), pas avec un jeu ni un lecteur. Limites : une application fermée pendant la baisse retrouve son volume à sa réouverture, en 5 s d’abord puis en 60 s au plus ; un volume qu’une application règle elle-même peut, dans environ 2 % des cas, être pris pour celui de rcord tant que la baisse dure | adapté à rcord |
| 13 | Disponibilité hors de l’application de bureau : aucune page officielle consultée ne la précise | section masquée dans le navigateur | non documenté : un navigateur ne donne pas accès au volume des autres applications |
| 14 | macOS et Linux | rien | non fait : API de session audio propre à Windows, section 9 |

## Arrière-plans de caméra

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 15 | Flou de l’arrière-plan | flou léger et flou fort | identique |
| 16 | Fonds proposés | six fonds dessinés sur l’appareil : Bureau, Studio sombre, Dégradé doux, Bibliothèque floutée, Salon lumineux, Aube | identique |
| 17 | Image personnelle (Nitro) | image personnelle pour tous, gardée en IndexedDB, jamais envoyée | adapté à rcord : pas de Nitro |
| 18 | Couleur unie | couleur unie | adapté à rcord : absente de Discord |
| 19 | Détection de la personne | modèle MediaPipe Selfie Segmenter servi par l’instance, Worker, 15 images par seconde, masque lissé | identique |
| 20 | Aperçu dans Voix & Vidéo | aperçu en direct, charge processeur affichée | identique ; charge : adapté à rcord |
| 21 | Choix depuis la caméra de l’appel | flèche à côté du bouton Caméra (menu « Arrière-plan de la caméra »), panneau dans le dock compact | identique |
| 21 bis | Effet impossible à charger ou arrêté en route (R2) | aucune image n’est envoyée : la caméra s’éteint, un avis « Caméra coupée » propose « Réessayer » ou « Activer sans arrière-plan » ; seul ce dernier choix montre la pièce. Un changement d’effet, de fond ou de caméra pendant l’appel relance la caméra aussitôt | adapté à rcord : l’image brute ne part jamais à la place de l’image demandée |
| 22 | Appareil trop lent | au-delà du budget d’une image pendant 3 s, ou modèle qui ne démarre pas : masque par mouvement de J39, ligne d’information, bouton « Réessayer la détection de la personne » | adapté à rcord : comportement de Discord sur un appareil lent non documenté |
| 23 | Navigateur | disponible aussi dans le client web | adapté à rcord : Discord la réserve à l’application |

## Statut de salon vocal

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 24 | Texte et emoji sous le salon occupé | texte d’une ligne sous le salon, 64 caractères au plus | adapté à rcord : limite de 64 fixée pour la liste des salons |
| 25 | Vu de qui voit le salon | événement envoyé aux seuls membres qui ont `VIEW_CHANNEL` | identique |
| 26 | Permission dédiée « Définir le statut du salon vocal » | personne connectée avec `SPEAK`, propriétaire du salon temporaire, ou `MANAGE_CHANNELS` | adapté à rcord : pas de permission de plus |
| 27 | Édition depuis la liste | crayon discret, suggestions « 🎮 En game », « 😌 Chill », « 📚 Études », « 🎵 Musique », bouton « Effacer » | adapté à rcord : suggestions |
| 28 | Effacé quand le salon se vide | effacement au départ du dernier participant, et balayage toutes les 15 s des statuts restés sur un salon vide (redémarrage du serveur) | identique |
| 29 | Modération du texte | AutoMod appliqué : refus 400 `40034` | adapté à rcord : la page de Discord n’en parle pas |

## Périphériques audio

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 30 | Listes de micros et de sorties dans Voix & Vidéo | icône et type (Casque, Micro-casque, Haut-parleurs, Micro USB ou studio, Micro intégré, Micro, Sortie audio) devant chaque périphérique | adapté à rcord : Discord n’affiche que le nom |
| 31 | Menus rapides du micro et du casque | mêmes icônes dans les menus de la barre utilisateur | adapté à rcord |
| 32 | Type déduit | libellés de `enumerateDevices`, et facteur de forme WASAPI dans l’application de bureau ; rien n’est envoyé | adapté à rcord |

## Annulation d’écho globale

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 33 | Discord n’annule l’écho que de sa propre voix | l’annuleur de WebView2 ne connaît que le son de rcord ; annuleur maison alimenté par la capture loopback non tenté | non fait : section 9 |
