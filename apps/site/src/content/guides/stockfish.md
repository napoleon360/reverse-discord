---
title: Stockfish pour les bots d’échecs
nav: Stockfish
group: exploitation
order: 1
summary: Installer le moteur sous Windows, Debian ou ARM64, et comprendre les limites que rcord lui impose.
---

Les bots d’échecs à 400 et 800 Elo, comme ceux de Puissance 4, sont calculés par `rcord-server` lui-même. Les niveaux 1350, 1500, 1800, 2000 et 2400 Elo demandent Stockfish, un moteur libre (GPLv3) que rcord lance comme un programme séparé, sans l’embarquer.

## Prérequis

- Une version récente de Stockfish, qui parle UCI et accepte `UCI_LimitStrength`.
- Le droit d’installer un paquet ou de copier un binaire sur la machine de `rcord-server`.

## Étapes

### Debian, Ubuntu et Raspberry Pi OS (x86_64 et ARM64)

```bash
sudo apt install stockfish
```

Le paquet installe le binaire dans `/usr/games`, que rcord fouille de lui-même. Sur un Pi, `install-pi.sh` installe ce paquet s’il manque, et continue si l’installation échoue.

### Windows

1. Téléchargez Stockfish depuis `stockfishchess.org` et décompressez l’archive.
2. Posez le chemin complet de l’exécutable avant de lancer l’instance.

```powershell
$env:RCORD_STOCKFISH_PATH = "C:\outils\stockfish\stockfish.exe"
.\tools\scripts\run-local.ps1 -Check
```

Avec `-Check`, le script indique s’il trouve Stockfish.

### Chemin personnalisé sous Linux

```env
RCORD_STOCKFISH_PATH=/opt/stockfish/stockfish
```

Sans cette variable, `stockfish` est cherché dans le `PATH`, puis dans `/usr/games` et `/usr/local/bin`. Sous systemd, le chemin doit être lisible par l’utilisateur `rcord`.

## Variables .env exactes

::env RCORD_STOCKFISH_PATH

## Vérification

Au démarrage, `rcord-server` vérifie que le binaire parle UCI et lit la plage d’Elo qu’il accepte.

```bash
sudo journalctl -u rcord-server -n 100 | grep -i stockfish
```

Le journal indique `stockfish answers: chess bots from 1350 Elo and game reviews use it`, ou la raison de l’échec. Dans l’interface, lancez une partie d’échecs en solo : les niveaux à partir de 1350 Elo ne sont plus grisés.

## Limites appliquées à chaque calcul

| Limite | Valeur |
| --- | --- |
| Fils et mémoire | `Threads 1`, `Hash 16` (Mo) |
| Force | `UCI_LimitStrength` et `UCI_Elo`, bornés par le moteur |
| Temps sans pendule | `movetime` de 500 ms |
| Temps avec pendule | Le trentième du temps restant, entre 50 et 500 ms |
| Calculs simultanés | Deux calculs de bots au plus sur toute l’instance |
| Attente | Un coup qui attend plus de 6 s une place compte comme un échec |
| Processus | Un par calcul de bot, fermé à la fin, tué s’il dépasse son délai (temps de réflexion plus 4 s) |

## Bilan de partie

Une partie d’échecs terminée peut recevoir un bilan : précision des deux camps, classification de chaque coup, explications et PGN annoté. Il est calculé une fois par Stockfish, enregistré, puis relu sans relancer le moteur. Sans Stockfish, le bilan garde l’ouverture, le matériel, les phases et le PGN, sans évaluation.

::env RCORD_CHESS_REVIEW_CONCURRENCY RCORD_CHESS_REVIEW_DEPTH RCORD_CHESS_REVIEW_MOVETIME_MS

| Limite | Valeur |
| --- | --- |
| Moteur | Un processus par bilan, `Threads 1`, `Hash 16`, `MultiPV 3`, en plus des calculs de bots |
| Priorité | Avant chaque position, le bilan attend que les bots aient fini de calculer (5 s au plus) |
| Taille | 300 demi-coups analysés au plus ; deux demandes pour la même partie partagent le calcul |
| Abus | 10 lancements par personne et par 10 minutes, 16 bilans en cours ou en attente sur l’instance |
| Arrêt | Le calcul s’arrête en moins de 3 s ; les bilans non terminés sont marqués interrompus |

Stockfish ne reçoit que la position en notation FEN calculée par rcord, jamais un pseudo ni un message. Chaque coup proposé est revérifié avant d’être joué. Après un échec, le bot réessaie une fois, puis la partie est annulée sur « le moteur du bot n’a pas répondu », sans carte de score.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Niveaux grisés, « Nécessite Stockfish sur le serveur » | Le binaire est introuvable, ou `RCORD_STOCKFISH_PATH` ne désigne pas un fichier. |
| Un niveau est marqué « Hors de la plage du moteur installé » | La version installée n’accepte pas cet Elo dans `UCI_Elo` : installez une version plus récente. |
| Partie annulée, « le moteur du bot n’a pas répondu » | La machine est saturée : deux calculs tournent déjà, ou le moteur a dépassé son délai. |
| Stockfish est tué sous systemd | Le service `rcord-server` est limité à 1 Go de mémoire, processus Stockfish compris. |
