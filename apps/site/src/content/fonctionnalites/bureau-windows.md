---
title: Application de bureau Windows
nav: Application Windows
group: usage
order: 7
summary: Ce que rcord.exe ajoute au navigateur, et comment il s’intègre à Windows sans droit d’administrateur.
---

`rcord.exe` affiche la même interface que le navigateur et se connecte au même serveur. Il ajoute ce qu’un onglet ne peut pas faire. Pour l’obtenir : [Télécharger rcord](/download).

## Ce que l’application ajoute

| Fonction | Détail |
| --- | --- |
| Zone de notification | Fermer la fenêtre ne quitte pas rcord : il reste connecté, à côté de l’horloge |
| Notifications de Windows | Mêmes règles que dans rcord : niveaux, sourdine, « Ne pas déranger » |
| Raccourcis dans tout Windows | Appuyer-pour-parler, micro et sourdine pendant un appel, fenêtre en arrière-plan |
| Passkeys Windows Hello | Par le composant `webauthn.dll` de Windows |
| Capture native | L’écran ou une fenêtre, jusqu’à 60 images par seconde, avec le son |
| Mini-overlay vocal | Les participants dans une petite fenêtre au-dessus des jeux |
| Activité en cours | Jeu enregistré ou musique, si vous l’activez |
| Liens `rcord://` | Une invitation ouvre l’application |
| Démarrage avec Windows | Désactivé par défaut |

## Adresse du serveur

Au premier lancement, saisissez l’adresse HTTPS de votre instance, par exemple `{{origin}}`. L’application refuse toute adresse en `http://` vers une autre machine que `localhost` ou `127.0.0.1`. L’adresse reste mémorisée sur le poste.

## Raccourcis globaux

rcord passe par l’enregistrement de raccourcis standard de Windows, sans crochet clavier ni pilote. Pendant un appel, ces touches sont réservées à rcord : choisissez une touche que vous ne tapez pas, comme F13 à F24, Pause ou une touche du pavé numérique. Ctrl, Maj, Alt ou Windows seuls ne peuvent pas servir de raccourci global.

## Mini-overlay vocal

C’est une simple fenêtre Windows toujours au premier plan : rien n’est injecté dans le jeu, ni DirectX ni Vulkan. Verrouillé, les clics le traversent vers le jeu et il ne prend jamais le focus.

## Session de jeu

Dès qu’un jeu enregistré démarre, rcord peut passer en « Ne pas déranger », afficher le mini-overlay, baisser les effets sonores et activer l’appuyer-pour-parler. À la fermeture du jeu, il rétablit vos réglages d’avant.

## Désinstaller

Paramètres de Windows › Applications installées › rcord › Désinstaller. La case « Supprimer les données de l’application » efface aussi la session et les réglages gardés sur le poste.

> [!NOTE] Limites connues
> Il n’existe pas d’application pour Linux, macOS ou téléphone : utilisez le navigateur. L’installateur n’est pas signé. Les raccourcis globaux et l’overlay n’ont pas été essayés face à un vrai jeu ni à un vrai anticheat.
