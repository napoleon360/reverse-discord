---
title: Profils et notes privées
nav: Profils et notes privées
group: usage
order: 2
summary: Ce que montre votre profil, ce qui reste privé, et les statuts que les autres voient.
---

## Votre profil

Cliquez sur votre nom dans la liste des membres, puis « Modifier mon profil ».

| Champ | Règle |
| --- | --- |
| Nom affiché | 32 caractères |
| Statut personnalisé | un emoji et 128 caractères, avec une échéance : 30 minutes, 1 heure, 4 heures, aujourd’hui, ou jamais |
| Avatar | PNG, JPEG, GIF ou WebP de 8 Mio au plus, recadré au carré et réduit à 256 × 256 pixels |
| Bannière | une image fixe ou animée |
| Bio | Markdown léger |

Le profil complet s’ouvre dans une grande fenêtre : bannière et avatar animés, décoration d’avatar, effet de profil, plaque, thème bicolore, badges, pronoms, dates d’arrivée, jeux préférés et comptes liés. Les décorations, effets et plaques viennent d’un catalogue livré avec rcord : rien ne s’achète.

### Profil par serveur

« Modifier le profil par serveur » donne un pseudo et une présentation propres à un serveur, sans toucher au profil du compte.

## Notes privées

Sur la carte d’un autre membre, le champ « Note » garde un mémo de 256 caractères au plus. Il est visible de vous seul, s’enregistre quand vous quittez le champ et figure dans l’export de vos données. La note s’écrit aussi depuis le profil complet.

Vous pouvez aussi donner à un ami un surnom privé, que vous êtes seul à voir.

## Carte d’un autre membre

Trois onglets : « Profil », « Serveurs en commun » et « Amis en commun ». La carte porte aussi le volume de la personne (de 0 à 200 %), réglé sur votre appareil seulement.

## Statut et présence

| Statut | Effet |
| --- | --- |
| En ligne | Visible des membres de vos serveurs et de vos amis. |
| Absent | Affiché tel quel aux autres. |
| Ne pas déranger | Coupe tous les sons et toutes les notifications ; vos amis proches passent encore. |
| Invisible | Vous apparaissez hors ligne tout en restant connecté. Personne ne voit votre statut personnalisé ni votre activité. |

Le statut choisi est enregistré sur le serveur : il survit à un rechargement et à une reconnexion.

## Activité en cours

Dans l’application Windows, rcord peut montrer ce que vous faites : « Joue à … » pour un jeu que vous avez enregistré, ou la musique en cours. Le partage est **coupé par défaut** : coupé, rien ne quitte votre PC. rcord compare la liste des processus de Windows toutes les 5 secondes, sans rien injecter dans le jeu.

Avec une connexion Spotify vérifiée, « Afficher Spotify comme statut » montre le titre écouté : voir [Connecter Spotify](/guides/oauth-spotify).

## Comptes liés

GitHub, Spotify, Twitch, Steam, Riot Games, YouTube, Bluesky, Reddit, Epic Games, Battle.net, Roblox, X, TikTok, AniList et un nom de domaine, chacun prouvé par le service lui-même. La grille ne montre que les services que l’administrateur a activés : voir [Connexions de comptes](/guides/oauth).

## Vos données

« Exporter mes données (JSON) » télécharge votre profil, vos serveurs, vos relations, vos messages non supprimés, vos notes, vos sessions et vos préférences. Aucun mot de passe, jeton ni secret n’y figure.

> [!NOTE] Limite connue
> La détection d’activité n’a pas été essayée face à un vrai anticheat.
