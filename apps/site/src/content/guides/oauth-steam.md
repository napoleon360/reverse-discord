---
title: Connexion Steam
nav: Steam
group: oauth
order: 5
summary: Steam passe par OpenID 2.0 : une clé Web API suffit, sans identifiant client ni clé de chiffrement.
---

Steam ne parle pas OAuth : rcord utilise OpenID 2.0 (`https://steamcommunity.com/openid/login`). Il n’y a donc ni identifiant client ni jeton à garder. La seule variable est la clé Web API, qui sert à lire le pseudo et la date de création du compte.

## Ce que fait rcord

- Le royaume OpenID (`openid.realm`) vaut `{{origin}}/`.
- L’adresse de retour vaut `{{origin}}/api/v1/connections/steam/callback`, suivie du `state` du flux.
- Chaque assertion est revérifiée auprès de Steam (`check_authentication`), et seule l’adresse de retour exacte du flux est acceptée.
- Le profil est lu par `ISteamUser/GetPlayerSummaries` avec votre clé.

## Prérequis

- `RCORD_PUBLIC_URL` posé, voir [Vue d’ensemble](/guides/oauth). `RCORD_OAUTH_ENC_KEY` n’est pas requise pour Steam : aucun jeton n’est stocké.
- Un compte Steam qui peut obtenir une clé Web API. Steam la refuse aux comptes limités, ceux qui n’ont encore rien acheté.

## Étapes

1. Ouvrez `https://steamcommunity.com/dev/apikey` avec votre compte Steam.
2. Dans « Nom de domaine », saisissez `{{host}}`, acceptez les conditions et validez.
3. Copiez la clé affichée et ajoutez-la à l’environnement de `rcord-server`.

```env
RCORD_OAUTH_STEAM_CLIENT_SECRET=<clé Web API Steam>
```

4. Redémarrez `rcord-server`.

## Variables .env exactes

::env RCORD_OAUTH_STEAM_CLIENT_SECRET RCORD_PUBLIC_URL

## Vérification

1. Le journal de démarrage liste `steam` dans `available=`.
2. Dans Paramètres → Connexions, « Connecter Steam » ouvre la page de connexion de Steam, qui nomme votre instance.
3. Le compte relié affiche le pseudo Steam.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Steam n’apparaît pas dans la grille | `RCORD_OAUTH_STEAM_CLIENT_SECRET` ou `RCORD_PUBLIC_URL` est vide. |
| Steam refuse de délivrer une clé | Le compte Steam est limité : utilisez un compte qui a déjà effectué un achat. |
| Le retour échoue | L’assertion n’a pas été confirmée par Steam, ou le flux a été repris depuis un autre navigateur : relancez depuis Paramètres → Connexions. |
| Le pseudo n’apparaît pas | La clé Web API est invalide ou révoquée : régénérez-la sur la même page. |
