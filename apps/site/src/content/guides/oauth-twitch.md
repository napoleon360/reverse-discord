---
title: Connexion Twitch
nav: Twitch
group: oauth
order: 4
summary: Enregistrer une application sur la console Twitch, en client confidentiel, sans aucune portée.
---

rcord relie un compte Twitch par OAuth 2.0 avec un secret client. Twitch ne propose pas PKCE pour ce flux : c’est le seul fournisseur OAuth de rcord sans PKCE. Aucune portée n’est demandée ; seul le profil public est lu (`https://api.twitch.tv/helix/users`).

## Prérequis

- Le socle commun en place : `RCORD_PUBLIC_URL` et `RCORD_OAUTH_ENC_KEY`, voir [Vue d’ensemble](/guides/oauth).
- Un compte Twitch avec la double authentification activée : la console développeur l’exige.

## Étapes

1. Sur `dev.twitch.tv/console`, ouvrez « Applications », puis « Register Your Application ». Les intitulés du portail peuvent évoluer.
2. Remplissez le formulaire.

| Champ | Valeur |
| --- | --- |
| Name | Le nom de votre instance (unique sur Twitch) |
| OAuth Redirect URLs | `{{origin}}/api/v1/connections/twitch/callback` |
| Category | Website Integration |
| Client Type | Confidential |

3. Créez l’application, ouvrez « Manage », copiez le « Client ID », puis « New Secret ».
4. Ajoutez les deux valeurs à l’environnement de `rcord-server`.

```env
RCORD_OAUTH_TWITCH_CLIENT_ID=<Client ID>
RCORD_OAUTH_TWITCH_CLIENT_SECRET=<Client Secret>
```

5. Redémarrez `rcord-server`.

## Variables .env exactes

::env RCORD_OAUTH_TWITCH_CLIENT_ID RCORD_OAUTH_TWITCH_CLIENT_SECRET RCORD_PUBLIC_URL RCORD_OAUTH_ENC_KEY

## Vérification

1. Le journal de démarrage liste `twitch` dans `available=`.
2. Dans Paramètres → Connexions, « Connecter Twitch » mène à l’écran d’autorisation.
3. Le compte relié s’affiche avec un lien vers `https://www.twitch.tv/<nom>`.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| « redirect_mismatch » | L’adresse de « OAuth Redirect URLs » diffère de `{{origin}}/api/v1/connections/twitch/callback`. |
| Impossible d’enregistrer l’application | La double authentification n’est pas activée sur le compte Twitch. |
| La tuile reste « Non configuré » | Le secret est vide : Twitch exige l’identifiant et le secret. |
| « Générer un nouveau secret » a cassé la connexion | Un nouveau secret invalide l’ancien : mettez à jour `RCORD_OAUTH_TWITCH_CLIENT_SECRET` et redémarrez. |
