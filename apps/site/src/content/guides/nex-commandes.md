---
title: Toutes les commandes de Nex
nav: Référence des commandes
group: nex
order: 3
summary: Les 176 commandes slash et les six menus contextuels, extraits du registre de Nex, filtrables par module et par droit.
---

Cette référence est extraite du registre de commandes de Nex lui-même, celui qu’il synchronise avec l’instance au démarrage. Elle ne contient aucune commande rédigée à la main.

## Comment lire la référence

- **Accès** indique la permission demandée au membre. « ou rôle modérateur » désigne les rôles réglés par `/config moderation role-ajouter`.
- **MP** marque les commandes utilisables en message privé avec Nex.
- `/config` demande **Gérer le serveur** ; `/owner` est réservé aux identifiants de `NEX_OWNER_IDS`.
- `/help` ouvre le centre d’aide de Nex dans rcord, avec les mêmes commandes.

## Référence filtrable {#reference}

::widget nex-commands

## Menus contextuels

Six entrées s’ajoutent au clic droit sur un membre ou sur un message.

| Menu | Cible |
| --- | --- |
| Infos membre | Membre |
| Casier | Membre |
| Warn rapide | Membre |
| Signaler au staff | Message |
| Infos / Traduire message | Message |
| Fond de carte XP | Message |

## Paliers de sanction

`/config moderation paliers` règle les sanctions automatiques d’après le nombre d’avertissements.

```text
/config moderation paliers 3:timeout:1h, 5:kick, 7:ban
```

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Une commande n’apparaît pas dans le menu slash | Nex n’a pas fini de synchroniser ses commandes, ou le serveur l’a désinstallé. |
| Nex refuse pour permission manquante | La colonne Accès donne le droit demandé ; les rôles modérateurs n’ouvrent jamais `/config`. |
| Une commande est refusée en message privé | Seules les commandes marquées MP fonctionnent en message privé. |
| `/owner` est refusé à tous | `NEX_OWNER_IDS` est vide. |
