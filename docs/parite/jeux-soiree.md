# Parité — Jeux de soirée (Mots Codés, Téléphone Arabe Dessiné, Petit Bac), classements et correctifs d’interface (J54)

Fiche de référence écrite avant l’intégration, marques relues ligne à ligne après l’intégration. Discord propose ses jeux sous forme d’**Activités** embarquées lancées depuis le lanceur d’applications (bouton à droite de la barre de saisie, ou icône fusée du salon vocal). **Gartic Phone** y est disponible comme Activité tierce ; il n’existe ni Codenames ni Petit Bac natifs : pour ces deux jeux, la référence de règles est le jeu de société publié (Codenames, Vlaada Chvátil, Czech Games Edition) et la règle courante du Petit Bac, et la référence d’ergonomie est **Codenames.game** et **Gartic Phone**. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- Discord, Activités en salon vocal et texte : `https://discord.com/blog/server-activities-games-voice-watch-together` (bouton fusée dans tout appel vocal, sur ordinateur, web et téléphone ; Activités dans les salons vocaux et les appels privés) ; article « Using Apps » du centre d’aide des applications, `https://support-apps.discord.com/hc/articles/26593412574359` (lanceur d’applications à droite de la barre de saisie ; dans un salon texte, un message annonce l’Activité et porte un bouton « Rejoindre » ; « Inviter à rejoindre » par clic droit sur le salon vocal).
- Discord, documentation des développeurs : `https://docs.discord.com/developers/activities/how-activities-work`, `https://docs.discord.com/developers/activities/design-patterns` (commande de point d’entrée qui poste un message de suivi dans le salon de lancement).
- Gartic Phone sur Discord : `https://medium.com/gartic/play-gartic-phone-on-discord-a-step-by-step-guide-to-casual-fun-c6357c3825ce` (salle d’attente, l’hôte lance la partie ; aperçu gratuit prolongé jusqu’au 15 juin 2023, Nitro ensuite selon l’éditeur, information de 2023) ; modes et réglages : `https://medium.com/gartic/the-ultimate-gartic-phone-guide-all-modes-explained-805404f94948`, `https://medium.com/gartic/unlocking-gartic-phone-how-to-fully-customize-your-gartic-phone-match-3c3d67f418de` (temps, enchaînement des tâches, tours, tableau des scores, secret, animation, durée estimée ; révélation de l’album réglable par l’hôte).
- Codenames : règle publiée (`https://cs.uwaterloo.ca/~dtompkin/archive/dtlib/base/Codenames.pdf`), `https://wikipedia.com/wiki/Codenames_(board_game)`, `https://officialgamerules.org/game-rules/codenames/` (indice d’un seul mot et d’un nombre, au plus nombre + 1 essais, au moins un essai, Assassin qui fait perdre aussitôt, 9 cartes pour l’équipe qui commence, 8 pour l’autre, 7 témoins, 1 Assassin). **Conflit relevé** : selon les sources, « 0 » laisse un nombre d’essais illimité ou un seul essai ; la consigne du jalon tranche (0 et ∞ : essais illimités jusqu’à une erreur ou « Terminer le tour »).
- Petit Bac : `https://regles2jeux.fr/la-regle-du-petit-bac/`, `https://regles2jeux.fr/compter-les-points-au-petit-bac/` (réponse unique 2 points, doublon 1 point, case vide 0), `https://www.regles-du-jeu.net/?p=8089` (une lettre, plusieurs catégories, un mot par catégorie). Le barème 10 / 5 / 0 de la consigne est la même règle multipliée par cinq. Aucune source ne fixe le « Stop ! » : la consigne le définit (débloqué quand une grille est pleine, 10 s de grâce).

## 1. Accès et lancement

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Discord : lanceur d’applications à droite de la barre de saisie d’un salon texte | bouton Activités à droite de la barre de saisie (`activity-button`) | identique |
| 1.2 | Discord : Activité lancée dans le salon vocal où l’on se trouve (fusée du salon vocal) | lanceur de la barre vocale ; depuis la barre de saisie d’un salon texte, le lanceur cible le salon vocal du même serveur où la personne est connectée (« Dans 🔊 nom ») | adapté à rcord : Discord ouvre une Activité de salon texte depuis la barre de saisie ; rcord vise le vocal en cours, puisque ces jeux se jouent à la voix, et garde le lancement en salon texte quand la personne n’est dans aucun vocal |
| 1.3 | Discord : hors d’un vocal, une Activité qui demande la voix n’est pas lançable | message clair dans le lanceur avec les salons vocaux du serveur à rejoindre en un clic | adapté à rcord : Discord n’offre pas de raccourci pour rejoindre un vocal depuis le lanceur |
| 1.4 | Discord : message dans le salon qui annonce l’Activité avec « Rejoindre » | carte d’invitation J52 | identique |
| 1.5 | Discord : jeux tiers soumis à Nitro ou à l’âge du compte | aucun abonnement ; l’administrateur de l’instance règle les Activités | adapté à rcord : pas de Nitro |
| 1.6 | Discord : Activités sur téléphone | lanceur, jeux et dessin au doigt en 390×844 | identique |

## 2. Mots Codés (`rcord:codenames`)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Codenames : deux équipes, un Maître-Espion par équipe, 4 joueurs et plus | 4 à 12 joueurs, équipes Rouge et Bleue, choix d’équipe et de rôle dans le salon de partie | identique |
| 2.2 | Codenames.game : répartition des équipes | bouton « Répartir équitablement » (hôte) | identique |
| 2.3 | 25 mots en grille 5×5, 9 / 8 / 7 / 1 | tirage par `OsRng` dans une banque de 600 mots et plus, équipe qui commence tirée au sort | identique |
| 2.4 | Carte clé vue des seuls Maîtres-Espions | couleurs des cartes non révélées dans la seule vue des Maîtres-Espions, jamais chez un Agent ni un spectateur | identique |
| 2.5 | Indice : un mot et un nombre ; mot de la grille interdit | un seul mot validé par le serveur (accents, casse, sous-chaîne et variantes des mots non révélés refusés), nombre de 0 à 9 ou ∞ | identique |
| 2.6 | Au moins un essai, au plus nombre + 1 | essais comptés par le serveur ; « Terminer le tour » après le premier essai | identique |
| 2.7 | 0 et ∞ : essais illimités | essais illimités jusqu’à une erreur ou « Terminer le tour » | adapté à rcord : les sources divergent sur 0, la consigne tranche |
| 2.8 | Témoin ou carte adverse : fin du tour ; Assassin : défaite immédiate | appliqué | identique |
| 2.9 | Victoire quand tous les agents d’une équipe sont trouvés (même par l’adversaire) | appliqué | identique |
| 2.10 | Codenames.game : sablier optionnel | chronomètre par tour de 60, 90 ou 120 s, ou illimité | identique |
| 2.11 | Codenames.game : pré-sélection visible des coéquipiers | pastilles des coéquipiers sur les cartes envisagées, en direct, puis validation explicite | identique |
| 2.12 | Codenames.game : historique des indices | historique des deux équipes | identique |
| 2.13 | Codenames Duet : jeu coopératif à deux | mode coopératif de 1 à 3 joueurs contre un Maître-Espion robot du serveur, tours limités | adapté à rcord : robot du serveur à la place d’une seconde carte clé |
| 2.14 | Spectateurs | vue Agent (aucune couleur cachée) | identique |

## 3. Téléphone Arabe Dessiné (`rcord:gartic`)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Gartic Phone : phrase, dessin, phrase… jusqu’à la fin du carnet | mode Classique | identique |
| 3.2 | Gartic Phone : modes rapides (Speedrun) | mode Express (30 s d’écriture, 45 s de dessin) | identique |
| 3.3 | Gartic Phone : temps réglable | durées d’écriture et de dessin choisies dans le salon de partie | identique |
| 3.4 | Gartic Phone : modes Animation, Secret, Icebreaker, Complément, Knock-off, Background… | non proposés | non fait : hors du périmètre du jalon (modes Classique et Express seulement) |
| 3.5 | Gartic Phone : 3 joueurs et plus ; mode Solo | 3 à 12 joueurs, plus une alternance courte à 2 et un entraînement libre à 1 | adapté à rcord : la consigne demande 2 joueurs et l’entraînement solo |
| 3.6 | Carnets parallèles : chacun traite un carnet différent à chaque tour | permutation sans collision pour tout N, prouvée par tests | identique |
| 3.7 | Chacun ne voit que l’étape précédente du carnet qu’il traite | seule l’étape précédente est envoyée, à la seule personne concernée | identique |
| 3.8 | Outils de dessin (pinceau, gomme, couleurs, épaisseur, annuler) | toile vectorielle de J53b (pinceau, gomme, palette, épaisseur, fond, annuler et rétablir) | identique |
| 3.9 | « Terminé » ; passage anticipé quand tout le monde a fini | bouton « Terminé », compteur des joueurs prêts, passage quand tous sont prêts | identique |
| 3.10 | Fin du temps : envoi du brouillon | brouillon envoyé d’office au chrono | identique |
| 3.11 | Album révélé étape par étape, piloté par l’hôte | album synchronisé (Précédent, Suivant, Carnet suivant, Lecture auto), même vue chez tous | identique |
| 3.12 | Album : réactions | réactions rapides sobres | identique |
| 3.13 | Album : téléchargement (GIF ou image) | téléchargement local d’un carnet (planche PNG) | adapté à rcord : planche fixe, pas de GIF animé |
| 3.14 | Partage de l’album | publication d’un carnet résumé dans le salon, seulement si l’hôte l’a activé dans le salon de partie | adapté à rcord : rien ne sort sans action explicite de l’hôte |
| 3.15 | Déconnexion d’un joueur | son carnet continue (page laissée vide et marquée), la partie n’attend pas | identique |

## 4. Petit Bac (`rcord:petitbac`)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Une lettre, plusieurs catégories | 7 catégories par manche, banque de 20 catégories et plus | identique |
| 4.2 | Catégories au choix des joueurs | éditeur de l’hôte : choisir, réordonner, ajouter des catégories personnelles bornées | identique |
| 4.3 | Lettre sans répétition dans la partie | tirage `OsRng`, lettres rares exclues par défaut | identique |
| 4.4 | « Stop ! » de la première grille pleine | « Stop ! » débloqué quand une grille est pleine, 10 s annoncées aux autres | identique |
| 4.5 | Barème : unique, doublon, vide | 10, 5 et 0 points | identique |
| 4.6 | Initiale contrôlée par les joueurs | contrôle automatique côté serveur (accents et casse) | adapté à rcord : arbitrage automatique de la seule initiale |
| 4.7 | Contestation à l’oral | contestation votée à la majorité, dans un temps borné ; seul un joueur qui n’a pas donné la même réponse peut la contester (le bouton n’apparaît pas sinon) ; égalité : la réponse reste | adapté à rcord : vote à distance |
| 4.8 | Plusieurs manches et total | 3 à 8 manches, classement cumulé, podium, revanche | identique |
| 4.9 | Jeu seul | mode contre-la-montre | adapté à rcord : absent de la règle de table |

## 5. Classements et fin de partie

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Discord : aucun classement de serveur pour les Activités natives | Top 10 par jeu et par serveur dans le salon de partie | adapté à rcord : absent de Discord, demandé par le jalon |
| 5.2 | Vie privée | rien en MP ; désactivable par l’administrateur ; remise à zéro d’un jeu ou de tout le serveur | adapté à rcord |
| 5.3 | Gartic Phone sur Discord : bouton pour rejouer | « Rejouer » sur la carte de fin dans le salon | identique |

## 6. Correctifs d’interface

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Discord : anneau vert de parole visible dans le salon vocal qu’on écoute | anneau vert seulement si l’on partage le même salon vocal ou le même appel | identique |
| 6.2 | Discord : plein écran d’un stream ou d’une Activité, barre qui s’efface, Échap pour sortir | plein écran commun aux Activités, aux streams et à Watch Together, barre effacée après 3 s, Échap ou bouton | identique |
| 6.3 | Discord : modales toujours au-dessus des lecteurs | échelle de couches commune (`--z-*` de `theme.css`, aucune valeur brute dans les composants), couches portées par `portal.ts` rattachées à `document.body`, au-dessus de Watch Together et de la scène, ou à l’élément en plein écran natif tant qu’il y en a un (`fullscreenchange`), sauf une couche qui contient une iframe, que le déplacement rechargerait ; Ctrl+K, l’aide des raccourcis et la boîte de réception quittent d’abord le plein écran natif ; les toasts et notifications de l’application ne s’affichent pas pendant le plein écran natif | adapté à rcord : en plein écran natif du navigateur, seul l’élément en plein écran est peint ; vérifié dans Chrome pour le menu d’un sélecteur et la palette, pas pour les toasts (section 9 de `ETAT_PROJET.md`) |
| 6.4 | Discord Watch Together (lecteur YouTube) : sous-titres activables | bouton CC propre à chaque spectateur, mémorisé sur l’appareil | identique |
| 6.5 | Puissance 4 | plateau refait (alvéoles creusées, jetons en relief à repère, chute amortie) | adapté à rcord : pas d’équivalent Discord, direction visuelle propre |

## 7. Salles d’attente refondues (J58-HS-a)

Sources : `https://docs.discord.com/developers/activities/design-patterns` ; salle d’attente de Gartic Phone, onglets « Presets » et « Custom settings » (`https://medium.com/gartic/unlocking-gartic-phone-how-to-fully-customize-your-gartic-phone-match-3c3d67f418de`) ; grille traditionnelle du Petit Bac (`https://regles2jeux.fr/la-regle-du-petit-bac/`).

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Gartic Phone : préréglages et réglages libres | Mots Codés : Détente, Chrono, Express ; Téléphone Arabe Dessiné : Classique, Express, Détente (90 s pour écrire, 150 s pour dessiner) ; Petit Bac : Express, Classique, Marathon ; « Personnalisé » sinon | identique |
| 7.2 | Gartic Phone : durées réglables | rythme en pastilles, temps d’écriture et de dessin dans des sélecteurs rcord | identique |
| 7.3 | Codenames.game : équipes visibles avant la partie | équipes et rôles dans la carte « Salon », équilibrer et mélanger ; minuteur en pastilles, tours de coopération dans un sélecteur rcord ; nombre d’un indice dans un sélecteur rcord | identique |
| 7.4 | Petit Bac : grille traditionnelle | pack « Classique 8 », « Culture Pop », « Complet », « Tout cocher » (garde vos catégories personnelles), « Tout vider » ; compteur « N catégories actives · 7 tirées à chaque manche » | adapté à rcord : packs absents de la règle de table, demandés pour aller vite |
| 7.5 | Petit Bac : ordre des catégories | réordonner par boutons (et Alt + flèches) ou par glisser-déposer, rang affiché sur chaque puce, noms jamais tronqués | identique |
| 7.6 | Petit Bac : catégories personnelles | ajout dans la liste même, 2 à 32 caractères, 10 au plus, 7 à 40 catégories actives ; enregistrement refusé sous 7 avec la raison, lancement bloqué tant que la liste n’est pas enregistrée | identique |
| 7.7 | État « prêt » | « Je suis prêt », pastille animée, compteur ; jamais bloquant | adapté à rcord : signal social |
| 7.8 | Mobile 390×844 | cartes empilées, pied d’action fixe, puces sur plusieurs lignes | identique |
| 7.9 | Contrôles du navigateur | aucun `select`, case à cocher ni bouton radio natif | adapté à rcord : composants de la charte |
