# Parité — Poker Texas Hold'em sans limite (J53c)

Fiche de référence écrite avant l’intégration, marques relues ligne à ligne après l’intégration. Discord a proposé **Poker Night**, une Activité embarquée de Texas hold'em : c’est la référence d’accès (lanceur, salon vocal, spectateurs, jetons fictifs). Pour les règles de table et l’ergonomie de jeu, le jalon prend pour référence **PokerStars** et **PokerNow**, et pour l’arbitrage les règles de la **Poker Tournament Directors Association (TDA)**. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- Discord : `https://support-apps.discord.com/hc/en-us/articles/26502258215703-Poker-Night-FAQ`. La page répond **403** aux lectures automatisées ; son contenu n’est connu que par les extraits des moteurs de recherche et par des copies tierces (`https://discord.fandom.com/wiki/Poker_Night`, `https://www.coursehero.com/file/179565056/Poker-Night-FAQ-Discordpdf/`). **Conflit non résolu** : la version actuelle de la FAQ annonce « jusqu’à 7 joueurs au total par partie » et 17 spectateurs de plus ; des copies plus anciennes et plusieurs guides tiers disent 8 joueurs. Le jalon demande 2 à 8 places : rcord retient 8.
- Discord (extraits de la même FAQ) : en mode « Casual », les gains sont remis à zéro en quittant la table ; en mode « Showdown », mise d’entrée prise sur une réserve de jetons ; achats cosmétiques liés au compte. Jetons sans valeur réelle (`https://rarepike.com/how-to-play-poker-on-discord/`, guide tiers).
- PokerNow : `https://network.pokernow.com/blog/2020-poker-now-recap` (banques de temps, mode spectateur, pause, journal de session téléchargeable), `https://network.pokernow.com/blog/update-january-11-2021` (joueurs absents).
- Salle d’attente et suivi de main (J58-HS-a) : `https://docs.discord.com/developers/activities/design-patterns` (consignes « How To Play » sans encombrement, invitation quand il manque des joueurs, navigation au clavier sans piège, couleurs contrastées et jamais seules, zone sûre sur téléphone ; la page ne parle ni de préréglages ni d’état « prêt »). PokerStars : la force de la main du joueur est affichée en bas à droite, au-dessus du curseur de mise, et peut être masquée par l’éditeur de disposition (`https://www.sites.google.com/site/starscaption/layout-editor`, guide communautaire et non officiel ; aucune page officielle de PokerStars trouvée).
- Règles d’arbitrage : règles TDA (bouton mort, tapis incomplet qui ne rouvre pas les enchères à un joueur qui a déjà parlé et ne fait pas face à au moins une relance complète, mains retournées sur un tapis quand l’action est close, jeton indivisible au premier joueur à gauche du bouton, ordre d’abattage : dernier agresseur de la river, sinon premier joueur à gauche du bouton). Ces règles sont citées de la règle publique, non relues en ligne pendant le jalon.

## 1. Accès et lancement

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Discord : Poker Night lancé depuis le lanceur d’Activités d’un salon vocal | « Poker » dans le catalogue natif de `ActivityLauncherModal` (onglet Jeux), lancé dans un salon vocal, texte ou un MP comme les autres jeux J53 | identique |
| 1.2 | Discord : permission « Utiliser les Activités », présence dans le salon vocal pour rejoindre | règles J52 conservées | identique |
| 1.3 | Discord : invitation postée dans le salon | carte d’invitation J52 (« Rejoindre », « Regarder ») | identique |
| 1.4 | Discord : achat de cosmétiques, déblocage par boost | aucun achat, aucun déblocage | adapté à rcord : pas de Nitro ni de boutique |
| 1.5 | Discord : restriction d’âge du jeu d’argent fictif | aucune restriction propre | adapté à rcord : jetons sans valeur, aucune passerelle monétaire ; l’administrateur de l’instance règle déjà les Activités |

## 2. Table, places et spectateurs

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Discord : 7 joueurs (ou 8 selon les copies), 17 spectateurs | 2 à 8 places ; spectateurs du siège J52 (bornés par la session) | adapté à rcord : 8 places demandées par le jalon |
| 2.2 | Jouer seul contre l’ordinateur | solo : 1 humain et 1 à 7 bots | adapté à rcord : Poker Night se joue entre humains seulement |
| 2.3 | Compléter une table de bots | table mixte : l’hôte ajoute des bots depuis le salon de partie, chacun avec son niveau | adapté à rcord : absent de Poker Night |
| 2.4 | PokerNow : placement libre aux sièges | placement tiré au sort au lancement (générateur initialisé sur l’entropie du système ; le paquet, lui, est mélangé par `OsRng`) | adapté à rcord : évite un avantage de position choisi |
| 2.5 | Rejoindre une table en cours | un arrivant regarde la partie en cours et joue à la suivante (revanche) | adapté à rcord : un tournoi à tapis égaux ne s’ouvre pas en cours de route |
| 2.6 | Spectateurs : ne voient jamais de carte cachée | vue de spectateur sans aucune carte privée, même après la main | identique |

## 3. Distribution et blinds

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Mélange équitable | mélange du serveur par `OsRng`, jamais sur le client | identique |
| 3.2 | Bouton, petite et grosse blind tournantes | pastille `D`, badges `PB` (petite blinde) et `GB` (grosse blinde), rotation à chaque main ; en tête-à-tête, `D` seul (« Bouton et petite blinde ») | identique |
| 3.3 | TDA : bouton mort (la grosse blind avance toujours d’un joueur ; petite blind morte ou bouton sur un siège vide après une élimination) | règle du bouton mort appliquée | identique |
| 3.4 | Face-à-face : le bouton paie la petite blind, parle en premier avant le flop, en dernier après | appliqué ; au passage de 3 à 2 joueurs, personne ne paie la grosse blind deux fois de suite | identique |
| 3.5 | Tapis de départ réglables | 500, 1 000, 2 000 ou 5 000 | adapté à rcord : choix bornés du jalon |
| 3.6 | Blinds de départ réglables | 5/10, 10/20 ou 25/50 | adapté à rcord : choix bornés du jalon |
| 3.7 | Blinds progressives | désactivées, ou palier suivant toutes les 5, 10 ou 15 minutes, ou toutes les 10, 20 ou 30 mains ; palier suivant annoncé sur la table | identique |
| 3.8 | Temps de réflexion | 15, 30 ou 45 s par tour, barre de temps sous la place qui parle et secondes dans la barre d’actions, bips les 5 dernières secondes | identique |
| 3.9 | PokerNow : banque de temps | aucune banque de temps | non fait : hors périmètre du jalon |
| 3.10 | Ante, straddle, bomb pot | aucun | non fait : hors périmètre du jalon (Texas hold'em sans limite classique) |

## 4. Enchères

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Se coucher, parole, suivre, miser, relancer, tapis | les six actions, validées par le serveur | identique |
| 4.2 | Relance minimale = dernière relance complète (grosse blind à défaut) | appliqué ; un tapis inférieur reste permis | identique |
| 4.3 | TDA : tapis incomplet qui ne rouvre pas les enchères | un joueur qui a déjà parlé ne peut que suivre ou se coucher, sauf s’il fait face au total à au moins une relance complète depuis sa dernière action | identique |
| 4.4 | Mise non suivie rendue | l’excédent non suivi revient au miseur avant le calcul des pots | identique |
| 4.5 | Fin de main quand tous se couchent sauf un | appliqué ; le gagnant ne montre rien, sauf s’il clique sur « Montrer » | identique |
| 4.6 | Joueur absent ou déconnecté | à l’expiration de son temps : parole si rien n’est à suivre, sinon couché ; après deux expirations de suite il passe « absent » et joue d’office aussitôt jusqu’à son retour (« Je suis de retour ») ; ses blinds restent dues | identique (PokerStars) |
| 4.7 | Reprise après rechargement | F5 et `RESUME` rendent la vue exacte (cartes, mises, temps restant) | identique |
| 4.8 | Se coucher alors que la parole est gratuite | permis | identique (PokerStars le permet) |

## 5. Pots et abattage

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Pot principal et pots secondaires, contributions des joueurs couchés comprises | calcul exact par paliers de contribution | identique |
| 5.2 | Partage exact d’un pot en cas d’égalité | appliqué par pot | identique |
| 5.3 | TDA : jeton indivisible au premier gagnant à gauche du bouton | appliqué, un jeton à la fois dans l’ordre des sièges ; règle écrite dans l’aide de la table | identique |
| 5.4 | Ordre d’abattage : dernier agresseur de la river, sinon premier joueur actif à gauche du bouton | appliqué | identique |
| 5.5 | Ne pas montrer une main battue (*muck*) | une main qui ne peut gagner aucun pot est cachée d’office ; interrupteur « Cacher ma main si elle perd » (actif par défaut) pour la montrer quand même, et bouton « Montrer mes cartes » pendant le paiement | identique (PokerStars) |
| 5.6 | TDA : mains retournées quand un tapis clôt l’action | cartes des joueurs encore en main montrées avant le tableau restant, dévoilé carte par carte | identique |
| 5.7 | Cartes des joueurs couchés | jamais montrées, à personne | identique |
| 5.8 | Main gagnante mise en valeur | les 5 cartes gagnantes surlignées, libellé français (« Full aux Rois par les 9 ») | identique |

## 6. Évaluateur

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Dix catégories, de la carte haute à la quinte flush royale | les dix | identique |
| 6.2 | Quinte basse A-2-3-4-5 (l’As vaut 1) | appliqué, la plus petite quinte | identique |
| 6.3 | Départage par les kickers | appliqué sur cinq cartes | identique |
| 6.4 | Meilleure combinaison de 5 cartes parmi 7 | rendue par le serveur à l’abattage | identique |

## 7. Fin de partie

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Élimination à zéro jeton | le joueur éliminé devient spectateur de la table et suit la fin | identique |
| 7.2 | Fin au dernier joueur | classement final ; fiche de résultat dans le salon si l’hôte l’a laissée activée | identique |
| 7.3 | Revanche | « Revanche » de l’hôte : nouvelle partie avec les mêmes réglages et les bots, sans recréer la session | identique |
| 7.4 | Quitter la table | quitter vaut abandon : main couchée, tapis retiré du jeu, classé au moment du départ | adapté à rcord : comme Poker Night en mode « Casual » (les jetons ne suivent pas le joueur) |
| 7.5 | Plus aucun humain à la table | la partie s’arrête, les bots restants classés par tapis | adapté à rcord : une table de bots seuls n’a aucun spectateur utile |

## 8. Bots

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 8.1 | Niveaux de difficulté | Débutant, Intermédiaire, Confirmé, Expert, badge sur le siège | adapté à rcord : absent de Poker Night |
| 8.2 | Bots honnêtes | un bot ne reçoit que sa propre vue (ses deux cartes et l’information publique), jamais le paquet ni les cartes adverses | adapté à rcord |
| 8.3 | Rythme lisible | pause de 350 à 900 ms avant chaque coup | adapté à rcord |

## 9. Interface

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 9.1 | Table ovale, sièges autour, tableau et pot au centre | feutrine, rebord, cartes et jetons aux couleurs de jeu propres au composant (`--rcord-poker-*`), plaques des sièges et barres aux couleurs du thème ; vérifié dans les six thèmes en 1440×900, 1280×720 et 390×844 | identique |
| 9.2 | Cartes nettes, jeu 4 couleurs | cartes SVG, option 4 couleurs (pique noir, cœur rouge, carreau bleu, trèfle vert) | identique (PokerStars) |
| 9.3 | Piles de jetons | un jeton dessiné suivi du montant exact devant chaque place | adapté à rcord : un montant chiffré reste lisible en 390 px, une pile ne l’est pas |
| 9.4 | Animations de distribution, retournement, jetons vers le pot, pot vers le gagnant | apparition des cartes distribuées et dévoilées (décalée carte par carte), entrée des mises, gain qui s’élève au-dessus du gagnant, cartes gagnantes soulevées ; pas de trajet animé des jetons vers le pot ; tout est coupé sous `prefers-reduced-motion` | adapté à rcord : animations de 200 à 260 ms imposées par la charte d’interface, un trajet de jetons lisible en demanderait le double |
| 9.5 | Joueur actif mis en valeur avec son temps | contour d’accent et barre de temps | identique |
| 9.6 | Barre d’actions : se coucher, parole ou suivre, miser ou relancer, raccourcis de mise, curseur, saisie exacte | identique, raccourcis `Min`, `1/2 Pot`, `Pot`, `Tapis` | identique |
| 9.7 | Raccourcis clavier | `F` se coucher, `C` parole ou suivre, `R` place le curseur dans le montant, `A` prépare le tapis, flèches : une grosse blinde de plus ou de moins, Entrée valide ; jamais dans un champ de saisie ni le compositeur | identique (PokerStars) |
| 9.8 | Historique de la main | journal compact des actions de la main en cours et des mains précédentes | identique (PokerNow) |
| 9.9 | Sons | distribution, parole, jetons, tapis, victoire, alerte de temps ; coupables | identique |
| 9.10 | Annonces aux lecteurs d’écran | `aria-live` des actions, des tours, des blinds, des gagnants et des éliminations | adapté à rcord : Poker Night n’en documente pas |
| 9.11 | Mobile | table verticale, sièges autour, sa main agrandie en bas, barre d’actions sous la table (boutons de 44 px), historique en dessous ; la salle défile au lieu de se comprimer | identique |

## 10. Jetons virtuels

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 10.1 | Jetons sans valeur réelle | mention permanente « Jetons virtuels uniquement, sans valeur monétaire » : dans le pied d’action de la salle d’attente (visible aussi en mode réduit) et sous la table, épinglée en bas de la salle ; sur une fenêtre de moins de 760 px de haut, la table descend à 300 px au lieu de 380 pour que la barre d’actions et la mention tiennent sans défiler ; mesurée entièrement visible, sans débordement vertical, en 1440×900, 1280×720 et 1280×640 au moment le plus haut (votre tour, barre de mise ouverte) depuis J58-HS-a | identique |
| 10.2 | Réserve de jetons entre parties, achats | aucune : chaque partie part de zéro, aucune passerelle avec l’économie de Nex (`/bourse`, soldes) ni avec de l’argent | adapté à rcord : séparation monétaire demandée par le jalon |

## 11. Interactions avec le reste de rcord

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 11.1 | Modération : expulsion, bannissement, retrait du salon | éviction J52 : vaut départ de la table (7.4) | identique |
| 11.2 | Mode réduit pendant une partie | table compacte et barre d’actions, sans le panneau latéral ; sous 768 px, bandeau de J52 | identique |
| 11.3 | Notifications | aucune notification propre ; l’invitation J52 suffit | identique |
| 11.4 | Anti-triche | aucun conseil d’action (se coucher, suivre, relancer) ni aucune cote contre les adversaires ; depuis J58-HS-a, le suivi en direct (13.8), désactivé par défaut, calcule sur l’appareil les chances de votre propre main à partir de vos deux cartes et du tableau visible, jamais des cartes adverses | adapté à rcord : jetons virtuels sans enjeu ; le suivi n’utilise que ce que le joueur voit déjà |

## 12. Initiatives (désactivables)

| # | Problème | rcord | Marque |
| --- | --- | --- | --- |
| 12.1 | Un débutant ne sait pas quelle main bat laquelle | onglet « Mains » du panneau de la table : les dix combinaisons dans l’ordre, avec un exemple en cartes et une phrase ; désactivable par « Aide-mémoire des mains » (onglet « Règles », section « Affichage ») | adapté à rcord : absent de Poker Night |
| 12.2 | Garder une trace d’une partie entre amis | bouton « Exporter (.txt) » de l’historique : fichier texte local des mains terminées, avec la mention des jetons virtuels et la règle du jeton indivisible, sans aucune carte que la personne n’a pas vue ; rien n’est envoyé au serveur ; désactivable par « Export texte de l’historique » | adapté à rcord : PokerNow propose un journal téléchargeable |

## 13. Salle d’attente et suivi de main (J58-HS-a)

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 13.1 | Discord (design patterns) : comment jouer, sans encombrer | en-tête avec l’emblème du jeu, sous-titre, badges (2 à 8 places, temps pour décider, robots disponibles, Texas Hold’em sans limite ; une partie de Poker n’a pas de durée fixe, le badge d’horloge donne donc le temps de parole) et « Les règles en trois étapes » repliables | identique |
| 13.2 | Poker Night : modes fixes (« Casual », « Showdown ») | préréglages en un clic Express (tapis 500, blindes qui montent toutes les 5 min, 15 s), Classique (1 000, blindes fixes, 30 s), Tournoi (2 000, montée toutes les 20 mains) ; « Personnalisé » s’allume dès qu’un réglage s’en écarte | adapté à rcord : réglages modifiables au lieu de modes figés, jetons sans réserve |
| 13.3 | Réglages de la table | pastilles segmentées (tapis, blindes, montée, fréquence, temps de parole), interrupteur « Publier le classement », niveau de chaque robot dans un sélecteur rcord ; aucun contrôle natif du navigateur | adapté à rcord : le niveau d’un robot (quatre choix) est une liste compacte sur la ligne de chaque robot, et non quatre pastilles, car la table compte jusqu’à sept robots et quatre pastilles par ligne déborderaient de la carte « Salon » à 390 px (section 8 d’`ETAT_PROJET.md`, décision 1 de J58-HS-a) |
| 13.4 | Discord (design patterns) : inviter quand il manque des joueurs | bloqueur dans le pied d’action (« Ajoutez au moins un robot pour jouer seul, ou attendez un autre joueur : il faut deux places occupées. ») et bouton « Inviter » de la scène | identique |
| 13.5 | État « prêt » (absent de la page Discord) | « Je suis prêt » sur votre ligne, pastille « Prêt » animée chez tous, compteur « N prêts sur M » ; l’hôte peut lancer sans attendre que tous soient prêts ; remis à zéro au retour en salle d’attente | adapté à rcord : signal social, jamais bloquant, pour ne pas figer une table par un absent |
| 13.6 | Mobile | cartes empilées en 390×844, pied d’action fixé en bas, cibles de 44 px | identique |
| 13.7 | PokerStars : force de la main affichée près de la barre de mise | pastille sous votre nom (« Paire de 6 », « Tirage couleur »), animée quand la main s’améliore, sans animation sous `prefers-reduced-motion` | identique |
| 13.8 | PokerStars : indicateur masquable | interrupteur « Suivi en direct de ma main » en tête de l’onglet « Mains », désactivé par défaut, modifiable en pleine main, mémorisé sur l’appareil et repris par les autres onglets ouverts | adapté à rcord : réglage de l’appareil, pas du compte (section 8 d’`ETAT_PROJET.md`) |
| 13.9 | Libellé de la main | badge « Actuelle » sur la combinaison tenue et libellé exact (« Double paire (Rois et 6) », « Couleur à Pique », « Full aux 7 par les Rois », « Quinte au Roi ») | identique |
| 13.10 | Statuts de chaque combinaison (absents des clients de référence) | « Actuelle », « Déjà dépassée », « Possible », « Impossible », chacun avec icône et texte | adapté à rcord : lisible sans la couleur |
| 13.11 | Chances de finir sur une combinaison | flop : énumération exacte des 1 081 tirages ; turn : 46 cartes avec le nombre de cartes utiles et leur liste (« 9 cartes · 19,6 % ») ; la ligne actuelle et les lignes possibles font 100 % ; calcul en moins de 5 ms, mémorisé | adapté à rcord : aucun client de référence ne le montre ; calcul local, cartes adverses jamais lues |
| 13.12 | Préflop | faisabilité exacte sans pourcentage : « Accessible · N cartes du tableau suffisent » ou « Théorique · il faut N cartes précises du tableau » | adapté à rcord : un pourcentage préflop sur les 2 118 760 tableaux possibles (5 cartes parmi 50) serait coûteux et peu parlant |
| 13.13 | River | seule la main finale reste « Actuelle », tout ce qui est plus fort devient « Impossible » | identique |
| 13.14 | Couché, éliminé, spectateur | état neutre « en attente de la prochaine main » et classement statique, plus de pastille | identique |
| 13.15 | Accessibilité | interrupteur au clavier, libellé de la main annoncé (`aria-live`), statuts en texte | identique |
