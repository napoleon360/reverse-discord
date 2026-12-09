---
title: Connexion Spotify
nav: Spotify
group: oauth
order: 3
summary: Une application Spotify en PKCE sans secret, ses deux portées et le statut « en écoute ».
---

rcord relie un compte Spotify par OAuth 2.0 avec PKCE `S256`, sans secret client. C’est le seul fournisseur qui alimente un statut d’activité : le titre en cours d’écoute.

## Ce que rcord demande à Spotify

| Portée | Usage |
| --- | --- |
| `user-read-private` | Lire le profil (`https://api.spotify.com/v1/me`). |
| `user-read-currently-playing` | Lire le titre en cours, seulement si le membre active « Afficher Spotify comme statut ». |

## Prérequis

- Le socle commun en place : `RCORD_PUBLIC_URL` et `RCORD_OAUTH_ENC_KEY`, voir [Vue d’ensemble](/guides/oauth).
- Un compte Spotify pour ouvrir le tableau de bord développeur.

## Étapes

1. Sur `developer.spotify.com`, ouvrez le Dashboard et créez une application (« Create app »). Les intitulés du portail peuvent évoluer.
2. Dans « Redirect URIs », ajoutez l’adresse exacte.

```text
{{origin}}/api/v1/connections/spotify/callback
```

3. Choisissez l’API « Web API », enregistrez, puis copiez le « Client ID ». Le « Client secret » ne sert pas : rcord utilise PKCE.
4. Ajoutez l’identifiant à l’environnement de `rcord-server`.

```env
RCORD_OAUTH_SPOTIFY_CLIENT_ID=<Client ID>
```

5. Redémarrez `rcord-server`.

> [!WARNING] Mode développement de Spotify
> Une application Spotify neuve est en « Development mode » : seuls les comptes que vous ajoutez à la main dans « User Management » peuvent s’y connecter, en nombre limité. Les autres membres obtiennent une erreur à l’autorisation. Ajoutez chaque membre concerné, ou demandez à Spotify l’extension de quota.

## Variables .env exactes

::env RCORD_OAUTH_SPOTIFY_CLIENT_ID RCORD_PUBLIC_URL RCORD_OAUTH_ENC_KEY

Aucun secret client n’est nécessaire pour Spotify : le flux PKCE s’en passe.

## Vérification

1. Le journal de démarrage liste `spotify` dans `available=`.
2. Dans Paramètres → Connexions, « Connecter Spotify » mène à l’écran d’autorisation de Spotify.
3. Cochez « Afficher Spotify comme statut », lancez un titre : votre statut affiche l’écoute en cours.

## Charge côté serveur

« Afficher Spotify comme statut » fait interroger Spotify par le serveur toutes les 30 secondes, pour au plus 200 membres connectés. C’est l’adresse IP de votre serveur que voit Spotify, pas celle des membres.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| « INVALID_CLIENT: Invalid redirect URI » | L’adresse déclarée diffère de `{{origin}}/api/v1/connections/spotify/callback`. |
| Un membre voit une erreur après l’autorisation, pas vous | L’application est en « Development mode » et ce membre n’est pas dans « User Management ». |
| Le statut d’écoute ne s’affiche pas | « Afficher Spotify comme statut » est décoché, ou la lecture est en pause : seul un titre en cours de lecture est montré. |
| L’essai local échoue avec `http://localhost` | Spotify exige `https://`, sauf pour une adresse de boucle locale écrite en IP. Essayez avec `RCORD_PUBLIC_URL=http://127.0.0.1:8080` et la même adresse de retour. |
