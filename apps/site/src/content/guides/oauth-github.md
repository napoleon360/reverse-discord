---
title: Connexion GitHub
nav: GitHub
group: oauth
order: 2
summary: Créer une OAuth App GitHub, déclarer l’adresse de retour exacte et poser les deux variables.
---

rcord relie un compte GitHub par OAuth 2.0 avec PKCE `S256`. Il ne demande aucune portée : seul le profil public est lu (`https://api.github.com/user`).

## Prérequis

- Le socle commun en place : `RCORD_PUBLIC_URL` et `RCORD_OAUTH_ENC_KEY`, voir [Vue d’ensemble](/guides/oauth).
- Un compte GitHub.

## Étapes

1. Sur GitHub, ouvrez Settings → Developer settings → OAuth Apps, puis « New OAuth App ». Les intitulés du portail peuvent évoluer.
2. Remplissez le formulaire.

| Champ | Valeur |
| --- | --- |
| Application name | Le nom de votre instance |
| Homepage URL | `{{origin}}` |
| Authorization callback URL | `{{origin}}/api/v1/connections/github/callback` |

3. Enregistrez, copiez le « Client ID », puis générez un « Client secret » et copiez-le aussitôt : GitHub ne le remontre pas.
4. Ajoutez les deux valeurs à l’environnement de `rcord-server`.

```env
RCORD_OAUTH_GITHUB_CLIENT_ID=<Client ID>
RCORD_OAUTH_GITHUB_CLIENT_SECRET=<Client secret>
```

5. Redémarrez `rcord-server`.

## Variables .env exactes

::env RCORD_OAUTH_GITHUB_CLIENT_ID RCORD_OAUTH_GITHUB_CLIENT_SECRET RCORD_PUBLIC_URL RCORD_OAUTH_ENC_KEY

## Vérification

1. Le journal de démarrage liste `github` dans `available=`.
2. Dans Paramètres → Connexions, la tuile GitHub propose « Connecter GitHub ».
3. Après l’autorisation, le compte apparaît avec son nom ; « Afficher sur mon profil » le rend visible, avec un lien vers `https://github.com/<nom>`.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| GitHub répond `redirect_uri_mismatch` | L’« Authorization callback URL » ne vaut pas exactement `{{origin}}/api/v1/connections/github/callback`. |
| GitHub n’apparaît pas dans la grille | L’identifiant ou le secret est vide, ou `RCORD_OAUTH_ENC_KEY` manque. |
| Le retour échoue avec un `state` refusé | Le flux a été terminé dans un autre navigateur, ou après 10 minutes : relancez depuis Paramètres → Connexions. |
