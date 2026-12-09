---
title: Personnalisation et accessibilité
nav: Personnalisation et accessibilité
group: usage
order: 6
summary: Thèmes, densité, CSS local assaini, accessibilité et tous les raccourcis clavier.
---

## Thèmes et apparence

Paramètres utilisateur › Apparence & Thèmes : six thèmes, dont Sombre et Clair, et une couleur d’accentuation. Ils sont enregistrés sur le serveur et suivent votre compte.

La personnalisation guidée règle, sur cet appareil seulement :

- la couleur d’accentuation et les fonds principal, latéral et des panneaux ;
- une police installée sur votre machine ;
- le rayon des coins, de 0 à 20 px ;
- la densité (Confort ou Compact) ;
- l’opacité et le flou des cartes ;
- une image de fond PNG, JPEG ou WebP de 5 Mo au plus.

## CSS local

Le gestionnaire de thèmes importe des fichiers `.css`, les active, les ordonne, les exporte et les édite en direct. Un thème peut redéfinir les jetons `--rcord-*`, par exemple `--rcord-bg-primary` ou `--rcord-brand`.

Tout reste sur l’appareil : rien n’est envoyé au serveur ni vu par les autres, et aucun JavaScript n’est jamais exécuté.

### Ce que l’assainisseur refuse

Chaque refus est signalé ligne par ligne.

| Refusé | Raison |
| --- | --- |
| `@import` | Chargerait une feuille depuis un autre site |
| `url()` autre qu’une image intégrée (`data:image/…`) ou un fragment | Aucune requête vers un tiers |
| `javascript:`, `vbscript:`, `expression()`, `behavior`, `-moz-binding` | Exécution de code |
| `@font-face` externe | Requête vers un tiers |
| Sélecteurs visant des mots de passe, des jetons ou des codes | Empêche un thème de lire un secret |

Plafond : 256 Ko pour tous les thèmes réunis.

### Mode sans échec

Si un thème rend l’écran illisible, **Ctrl+Maj+F12** coupe aussitôt tout le CSS personnalisé, y compris après un rechargement. Le petit bouclier en bas à gauche fait la même chose.

> [!WARNING] Un thème peut tromper
> Un thème importé ne peut rien exécuter, mais il peut dessiner un faux message à l’écran. N’importez que des thèmes dont vous avez lu le contenu.

## Accessibilité

Paramètres › Accessibilité, sur cet appareil :

- contraste élevé ;
- réduction des animations ;
- taille de police de 12 à 20 px ;
- saturation des couleurs ;
- lecture vocale des nouveaux messages du salon ouvert, par la voix du système.

L’interface se parcourt entièrement au clavier. Les listes déroulantes sont propres à rcord : Flèches, Début, Fin, Entrée ou Espace, Échap, et saisie des premières lettres. Sous 768 pixels de large, la navigation et les membres s’ouvrent en tiroirs, et chaque cible fait au moins 44 × 44 pixels.

## Mode Streamer

Il s’active à la main, ou seul pendant un partage d’écran. Il floute les liens d’invitation et les informations personnelles (adresses des sessions, adresse du serveur, secret et codes de double authentification), et coupe les notifications et les sons. Chaque effet se désactive séparément.

## Raccourcis clavier {#raccourcis}

`?` hors d’un champ, ou Ctrl+`/` partout, affiche cette liste dans rcord. Sur macOS, Cmd remplace Ctrl.

::widget shortcuts

Paramètres › Raccourcis clavier permet de les modifier : palette, boîte de réception, recherche, aide, micro et sourdine. Deux actions sur la même combinaison sont signalées.

## Langue

L’interface est en français. Le choix « English » ne traduit que le menu des paramètres, les dates et la lecture vocale.
