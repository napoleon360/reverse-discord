---
title: Vocal, vidéo, partage d’écran et appels
nav: Vocal, vidéo et partage d’écran
group: usage
order: 3
summary: Les trois chemins du son, ce qui est chiffré et ce qui ne l’est pas, les qualités de diffusion et les outils d’un salon vocal.
---

## Rejoindre un salon vocal

Un clic sur un salon vocal le rejoint. Les participants s’affichent sous le salon, avec un anneau vert quand ils parlent. Le dock vocal, en bas de la colonne des salons, porte l’état de la connexion, la caméra, le partage d’écran, la scène et le soundboard. Le micro et le casque se pilotent dans la barre du compte.

## Les trois chemins du son

rcord choisit seul le chemin, et l’affiche dans le dock.

| Chemin | Quand | Protection |
| --- | --- | --- |
| Relais média de l’instance (SFU) | Par défaut, en UDP sur le port 50000 | DTLS-SRTP entre vous et le serveur |
| Pair-à-pair | Quand le relais média est injoignable ; le salon y reste jusqu’à ce qu’il soit vide | DTLS-SRTP entre les navigateurs |
| Relais WebSocket du serveur | Quand aucun chemin UDP ne passe : il passe partout où l’interface passe | HTTPS seulement |

> [!WARNING] La voix n’est pas chiffrée de bout en bout
> Par le relais média, le serveur déchiffre le son pour le redistribuer. Par le relais WebSocket, le son et l’image traversent le serveur protégés par HTTPS seulement. Le chiffrement de bout en bout de rcord concerne les conversations secrètes écrites : voir [Sécurité du compte et E2EE](/fonctionnalites/compte-securite).

Le relais WebSocket demande un navigateur qui encode l’Opus et le VP8 par WebCodecs ; seul Chrome a été essayé. L’administrateur peut ajouter un relais TURN : voir [Vocal, TURN et pare-feu](/guides/vocal-turn-pare-feu).

## Réglages audio

- **Profil d’entrée** : « Isolement de la voix » (annulation d’écho, suppression de bruit, gain automatique), ou un profil personnalisé.
- **Filtre de bruit local**, calculé sur votre appareil.
- **Volumes** du micro et du haut-parleur de 0 à 200 %, et volume par personne de 0 à 200 % sur votre appareil.
- **Appuyer-pour-parler** : touche au choix, délai de relâchement de 0 à 500 ms.
- **Test du micro** avec une jauge.

Au-delà de 100 %, les volumes n’ont jamais été vérifiés à l’oreille.

## Chuchoter

Clic droit sur un participant, « Chuchoter à … » : vous ne parlez plus qu’à cette personne, ou à dix personnes au plus. Les autres ne reçoivent aucun son : le serveur ne leur transmet rien. Un clic sur le bandeau vous fait de nouveau parler à tout le salon.

## Partage d’écran et caméra

« Partager l’écran » ouvre la fenêtre de partage : résolution (720p, 1080p, 1440p), fluidité (30 ou 60 images par seconde) et « Partager l’audio ».

| Chemin de la vidéo | Ce qui est envoyé |
| --- | --- |
| Relais média (SFU) | Plusieurs couches de qualité ; chaque spectateur choisit « Auto », « 720p » ou « 1080p » |
| Relais WebSocket | Une seule qualité, VP8, environ 15 images par seconde, 1280 × 720 au plus pour l’écran |

Il faut la permission « Partager son écran ». Dans l’application Windows, rcord capture lui-même l’écran ou la fenêtre choisis, sans rien injecter dans les autres programmes.

### La scène

Rien n’est reçu tant que vous ne cliquez pas sur « Regarder ». La scène affiche un flux en grand et les autres en vignettes, ou une grille de quatre flux. Au survol : qualité de réception, plein écran, résolution et débit reçus.

## Conférences

Un salon Conférence sépare la scène et le public : les auditeurs sont muets côté serveur et lèvent la main pour parler.

## Soundboard

Chaque serveur a ses sons, joués dans le salon vocal. Leur volume se règle sur votre appareil.

## Regarder et dessiner ensemble

- **Watch Together** : une file de vidéos YouTube lue en même temps par tout le salon, pilotée par l’hôte ou partagée.
- **Tableau blanc** : traits, formes, texte et curseurs en direct, export PNG.

Les mini-jeux se lancent du même endroit : voir [Mini-jeux et activités](/fonctionnalites/mini-jeux).

## Appels privés

« Appeler » dans le menu d’un membre ou d’une conversation privée lance un appel direct, avec les mêmes chemins et les mêmes outils.

## Sons de l’interface

rcord a 90 sons d’interface, sous licence libre ou synthétisés pour le projet. Un volume global et un interrupteur par effet se règlent dans Paramètres › Voix & Vidéo › Sons, et restent sur l’appareil.

> [!NOTE] Limites connues
> Rien n’a encore tourné sur un vrai Raspberry Pi ni entre deux machines : les mesures viennent de Windows, dans Chrome, contre les vrais exécutables. L’annulation d’écho n’a pas été vérifiée sur le son relayé par WebSocket : utilisez un casque.
