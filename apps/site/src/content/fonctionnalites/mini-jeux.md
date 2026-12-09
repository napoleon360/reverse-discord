---
title: Mini-jeux et activités
nav: Mini-jeux et activités
group: usage
order: 5
summary: Huit jeux natifs arbitrés par le serveur, sans abonnement ni achat, avec leurs réglages exacts.
---

Les jeux se lancent depuis le bouton « Activités » de la barre vocale ou de la barre de saisie. Une carte d’invitation apparaît dans le salon, avec « Rejoindre l’activité » et « Regarder ». Il faut la permission « Utiliser les Activités ».

Le serveur est l’arbitre de chaque partie : un coup invalide est refusé, les pendules sont tenues côté serveur, les mélanges et tirages viennent du générateur aléatoire du système. Un spectateur ne voit jamais une carte, un mot ou une réponse cachés.

## Échecs

| | |
| --- | --- |
| Joueurs | 2, ou 1 contre un bot ; spectateurs admis |
| Réglages | Cadence, couleur de l’hôte, partie unique, BO3 ou BO5, reprise de coup, nulles automatiques |
| En partie | Coups anticipés, proposition de nulle, abandon, revanche, export PGN |
| Bots | 400 et 800 Elo (moteur de rcord) ; 1350, 1500, 1800, 2000 et 2400 Elo (Stockfish) |

Sans Stockfish sur le serveur, les cinq niveaux hauts sont grisés : voir [Stockfish](/guides/stockfish). Il n’y a pas de classement Elo.

## Puissance 4

| | |
| --- | --- |
| Joueurs | 2, ou 1 contre l’ordinateur |
| Réglages | Premier joueur (aléatoire, hôte, invité), partie unique, BO3 ou BO5 |
| Ordinateur | Quatre niveaux : Facile, Moyen, Difficile, Maître |

## Poker Texas Hold’em sans limite

| | |
| --- | --- |
| Joueurs | 2 à 8 places, bots au choix de l’hôte ; seul, 1 humain et 1 à 7 bots |
| Tapis de départ | 500, 1 000, 2 000 ou 5 000 |
| Blinds | 5/10, 10/20 ou 25/50 ; progressives toutes les 5, 10 ou 15 minutes, ou toutes les 10, 20 ou 30 mains |
| Règles | Bouton mort et tapis incomplet traités selon les règles d’arbitrage de tournoi |

Les jetons n’ont aucune valeur et rien ne s’achète. Un arrivant regarde la partie en cours et joue à la suivante.

## Mots Codés

| | |
| --- | --- |
| Joueurs | 4 à 12, en équipes Rouge et Bleue ; mode coopératif de 1 à 3 joueurs contre un Maître-Espion robot |
| Grille | 25 mots, tirés dans une banque de plus de 600 mots |
| Indice | Un mot et un nombre, validés par le serveur |
| Chronomètre | 60, 90 ou 120 secondes par tour, ou illimité |

## Téléphone Arabe Dessiné

| | |
| --- | --- |
| Joueurs | 3 à 12 ; alternance courte à 2, entraînement libre à 1 |
| Modes | Classique, ou Express (30 secondes d’écriture, 45 secondes de dessin) |
| Album | Révélé étape par étape par l’hôte, téléchargeable en planche PNG |

Chacun ne reçoit que l’étape précédente du carnet qu’il traite.

## Petit Bac

| | |
| --- | --- |
| Manches | 3 à 8, 7 catégories par manche |
| Barème | 10 points pour une réponse unique, 5 pour un doublon, 0 pour une case vide |
| Arbitrage | Initiale contrôlée par le serveur ; contestation votée à la majorité |
| Seul | Mode contre-la-montre |

« Stop ! » se débloque quand une grille est pleine : les autres ont alors 10 secondes.

## Sketch & Guess

| | |
| --- | --- |
| Joueurs | 1 à 12 |
| Manches | 2 à 5 ; 60, 75 ou 90 secondes de dessin |
| Mots | Trois mots au choix, 15 secondes pour choisir ; 572 mots français, et jusqu’à 100 mots de l’hôte |
| Outils | Pinceau, gomme, 10 couleurs, épaisseur de 2 à 40, annuler et rétablir |

## Quiz

| | |
| --- | --- |
| Questions | 150 questions en français, 6 catégories de 25, chacune avec explication et source |
| Partie | 5, 10, 15 ou 20 questions ; un quiz importé de 1 à 50 questions |
| Seul | Mode solo, lancement immédiat |

Un quiz importé reste dans la mémoire de la session : il n’est jamais écrit sur le disque.

## Autres activités

- **Watch Together** et **tableau blanc** : voir [Vocal, vidéo et partage d’écran](/fonctionnalites/vocal-video).
- **Applications embarquées** : un développeur peut publier sa propre activité avec le SDK des activités, décrit dans `docs/protocol/activities.md`.

> [!NOTE] Limites connues
> Les réponses de la banque du Quiz restent à relire par un humain. Les jeux n’ont pas été essayés sur un vrai téléphone.
