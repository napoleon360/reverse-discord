---
title: Connexion Riot Games
nav: Riot Games
group: oauth
order: 6
summary: Riot Sign On n’est ouvert qu’aux applications approuvées par Riot : la démarche, les trois variables et la grappe régionale.
---

rcord relie un compte Riot par Riot Sign On (RSO) : OAuth 2.0 avec PKCE `S256`, secret client envoyé en HTTP Basic. Le profil affiche le Riot ID exact `gameName#tagLine`, sans lien ; l’identifiant interne est le `puuid`.

> [!WARNING] Une clé de développement ne suffit pas
> RSO n’est ouvert qu’aux développeurs qui détiennent une clé d’API de niveau production. Une clé de développement ou personnelle ne donne pas accès à `auth.riotgames.com`. Sans application approuvée par Riot, la tuile reste « Non configuré » : c’est l’état de livraison.

## Ce que rcord demande à Riot

| Élément | Valeur |
| --- | --- |
| Autorisation | `https://auth.riotgames.com/authorize` |
| Jeton | `https://auth.riotgames.com/token`, authentification « Client Secret Basic » |
| Portées | `openid offline_access` |
| Compte | `https://<grappe>.api.riotgames.com/riot/account/v1/accounts/me` |
| Adresse de retour | `{{origin}}/api/v1/connections/riot/callback` |

## Prérequis

- Le socle commun en place : `RCORD_PUBLIC_URL` et `RCORD_OAUTH_ENC_KEY`, voir [Vue d’ensemble](/guides/oauth).
- Une page de confidentialité à présenter à Riot : la page « Confidentialité & Données » de votre instance convient.

## Étapes

Les intitulés exacts du portail sont à confirmer au moment de la demande.

1. Sur `developer.riotgames.com`, enregistrez votre instance comme produit et demandez une clé de production. Décrivez l’usage : afficher sur le profil rcord un Riot ID prouvé par Riot.
2. Demandez l’intégration Riot Sign On pour ce produit. Seule une application approuvée reçoit un identifiant client RSO et son secret.
3. Faites enregistrer l’adresse de retour exacte et l’authentification du client par « Client Secret Basic ».

```text
{{origin}}/api/v1/connections/riot/callback
```

4. Ajoutez les trois variables à l’environnement de `rcord-server`. La grappe est celle la plus proche du serveur ; les comptes sont identiques dans toutes.

```env
RCORD_OAUTH_RIOT_CLIENT_ID=<identifiant client RSO>
RCORD_OAUTH_RIOT_CLIENT_SECRET=<secret client RSO>
RCORD_OAUTH_RIOT_REGION=europe
```

5. Redémarrez `rcord-server`.

## Variables .env exactes

::env RCORD_OAUTH_RIOT_CLIENT_ID RCORD_OAUTH_RIOT_CLIENT_SECRET RCORD_OAUTH_RIOT_REGION RCORD_PUBLIC_URL RCORD_OAUTH_ENC_KEY

## Vérification

1. Le journal de démarrage liste `riot` dans `available=`.
2. Dans Paramètres → Connexions, « Connecter Riot Games » mène à la connexion Riot.
3. Après un changement de Riot ID, « Actualiser » met le profil à jour ; le jeton de rafraîchissement tourne à chaque actualisation.

> [!NOTE] Non essayé avec un vrai compte Riot
> D’après le guide d’administration du dépôt, ce flux n’a tourné que contre un faux serveur RSO local, dans les tests automatiques et un scénario Chrome. L’essai avec une vraie application approuvée reste à faire.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Le serveur refuse de démarrer | `RCORD_OAUTH_RIOT_REGION` ne vaut ni `europe`, ni `americas`, ni `asia`. |
| Riot Games n’apparaît pas dans la grille | L’identifiant ou le secret manque, ou `RCORD_OAUTH_ENC_KEY` est vide. |
| Riot refuse l’adresse de retour | Elle n’a pas été enregistrée à l’identique, ou son origine diffère de `RCORD_PUBLIC_URL`. |
| `invalid_client` au point de jeton | L’application n’est pas réglée en « Client Secret Basic ». |
