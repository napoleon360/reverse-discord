---
title: Connexions de comptes tiers
nav: Vue d’ensemble
group: oauth
order: 1
summary: Les quinze connexions vérifiées de rcord, leurs adresses de retour exactes et le socle commun à poser avant tout fournisseur.
---

Une connexion affiche sur le profil d’un membre un compte externe prouvé par le service lui-même, jamais saisi à la main. Le code de `rcord-server` en connaît quinze, et pas une de plus.

## Les quinze fournisseurs du code

| Fournisseur | Méthode | Portées demandées | Variables | Guide |
| --- | --- | --- | --- | --- |
| GitHub | OAuth 2.0, PKCE `S256` | aucune (profil public) | `RCORD_OAUTH_GITHUB_CLIENT_ID`, `RCORD_OAUTH_GITHUB_CLIENT_SECRET` | [GitHub](/guides/oauth-github) |
| Spotify | OAuth 2.0, PKCE `S256`, sans secret | `user-read-private user-read-currently-playing` | `RCORD_OAUTH_SPOTIFY_CLIENT_ID` | [Spotify](/guides/oauth-spotify) |
| Twitch | OAuth 2.0, secret client | aucune (profil public) | `RCORD_OAUTH_TWITCH_CLIENT_ID`, `RCORD_OAUTH_TWITCH_CLIENT_SECRET` | [Twitch](/guides/oauth-twitch) |
| Steam | OpenID 2.0 | sans objet | `RCORD_OAUTH_STEAM_CLIENT_SECRET` | [Steam](/guides/oauth-steam) |
| Riot Games | Riot Sign On, OAuth 2.0, PKCE `S256` | `openid offline_access` | `RCORD_OAUTH_RIOT_CLIENT_ID`, `RCORD_OAUTH_RIOT_CLIENT_SECRET`, `RCORD_OAUTH_RIOT_REGION` | [Riot Games](/guides/oauth-riot) |
| YouTube | OAuth 2.0, PKCE `S256` | `youtube.readonly` | `RCORD_OAUTH_YOUTUBE_CLIENT_ID`, `RCORD_OAUTH_YOUTUBE_CLIENT_SECRET` | [J57](#fournisseurs-ajoutes-en-j57) |
| Bluesky | OAuth d’ATProto : PAR, PKCE `S256`, DPoP | `atproto` | `RCORD_OAUTH_BLUESKY_ENABLED` | [J57](#fournisseurs-ajoutes-en-j57) |
| Reddit | OAuth 2.0, PKCE `S256` | `identity` | `RCORD_OAUTH_REDDIT_CLIENT_ID`, `RCORD_OAUTH_REDDIT_CLIENT_SECRET`, `RCORD_OAUTH_REDDIT_USERNAME` | [J57](#fournisseurs-ajoutes-en-j57) |
| Epic Games | OAuth 2.0, PKCE `S256` | `basic_profile` | `RCORD_OAUTH_EPIC_CLIENT_ID`, `RCORD_OAUTH_EPIC_CLIENT_SECRET` | [J57](#fournisseurs-ajoutes-en-j57) |
| Battle.net | OAuth 2.0, PKCE `S256` | `openid` | `RCORD_OAUTH_BATTLENET_CLIENT_ID`, `RCORD_OAUTH_BATTLENET_CLIENT_SECRET`, `RCORD_OAUTH_BATTLENET_REGION` | [J57](#fournisseurs-ajoutes-en-j57) |
| Roblox | OAuth 2.0, PKCE `S256` | `openid profile` | `RCORD_OAUTH_ROBLOX_CLIENT_ID`, `RCORD_OAUTH_ROBLOX_CLIENT_SECRET` | [J57](#fournisseurs-ajoutes-en-j57) |
| X | OAuth 2.0, PKCE `S256` | `users.read tweet.read offline.access` | `RCORD_OAUTH_X_CLIENT_ID`, `RCORD_OAUTH_X_CLIENT_SECRET` | [J57](#fournisseurs-ajoutes-en-j57) |
| TikTok | Login Kit v2, PKCE (défi hexadécimal) | `user.info.basic` | `RCORD_OAUTH_TIKTOK_CLIENT_KEY`, `RCORD_OAUTH_TIKTOK_CLIENT_SECRET` | [J57](#fournisseurs-ajoutes-en-j57) |
| AniList | OAuth 2.0, PKCE `S256` | aucune | `RCORD_OAUTH_ANILIST_CLIENT_ID`, `RCORD_OAUTH_ANILIST_CLIENT_SECRET` | [J57](#fournisseurs-ajoutes-en-j57) |
| Domaine | DNS TXT ou fichier `.well-known` | sans objet | `RCORD_DNS_RESOLVER` (hors Linux) | [Domaine](/guides/connexion-domaine) |

rcord n’a pas de connexion Discord, Google, Instagram, Crunchyroll, Xbox ni PlayStation : un fournisseur absent de ce tableau n’existe pas dans le code.

## Adresses de retour pour votre instance

L’adresse de retour est toujours `<RCORD_PUBLIC_URL>/api/v1/connections/<fournisseur>/callback`. Avec le domaine saisi dans la barre de contexte :

| Fournisseur | Adresse de retour exacte |
| --- | --- |
| GitHub | `{{origin}}/api/v1/connections/github/callback` |
| Spotify | `{{origin}}/api/v1/connections/spotify/callback` |
| Twitch | `{{origin}}/api/v1/connections/twitch/callback` |
| Steam | `{{origin}}/api/v1/connections/steam/callback` |
| Riot Games | `{{origin}}/api/v1/connections/riot/callback` |
| YouTube, Reddit, Epic Games, Battle.net, Roblox, X, TikTok, AniList | `{{origin}}/api/v1/connections/<youtube, reddit, epic, battlenet, roblox, x, tiktok ou anilist>/callback` |
| Bluesky | `{{origin}}/api/v1/connections/bluesky/callback` (publiée par rcord dans son document de métadonnées, rien à déclarer) |

## Prérequis

- Une instance servie en HTTPS sur un nom fixe.
- `RCORD_PUBLIC_URL`, source unique de l’adresse de retour : le serveur ne la déduit jamais de l’en-tête `Host`.
- `RCORD_OAUTH_ENC_KEY`, qui chiffre les jetons en base. `install-pi.sh` la tire au hasard ; ailleurs, générez-la.

## Étapes

1. Posez le socle commun.

```bash
openssl rand -hex 32
```

```env
RCORD_PUBLIC_URL={{origin}}
RCORD_OAUTH_ENC_KEY=<la valeur tirée ci-dessus>
```

2. Suivez le guide de chaque fournisseur voulu pour créer l’application et poser ses identifiants.
3. Redémarrez `rcord-server` et lisez la ligne de démarrage.

```bash
sudo journalctl -u rcord-server -n 80 | grep "verified account connections"
```

Elle liste les fournisseurs prêts (`available=`) et les autres (`unavailable=`), avec un avertissement par prérequis manquant.

4. Testez dans Paramètres → Connexions : la grille « Ajouter une connexion » ne montre que les fournisseurs prêts ; si aucun ne l’est, une note renvoie à l’administrateur.

## Variables .env exactes

::env RCORD_PUBLIC_URL RCORD_OAUTH_ENC_KEY RCORD_OAUTH_GITHUB_CLIENT_ID RCORD_OAUTH_GITHUB_CLIENT_SECRET RCORD_OAUTH_SPOTIFY_CLIENT_ID RCORD_OAUTH_TWITCH_CLIENT_ID RCORD_OAUTH_TWITCH_CLIENT_SECRET RCORD_OAUTH_STEAM_CLIENT_SECRET RCORD_OAUTH_RIOT_CLIENT_ID RCORD_OAUTH_RIOT_CLIENT_SECRET RCORD_OAUTH_RIOT_REGION RCORD_OAUTH_YOUTUBE_CLIENT_ID RCORD_OAUTH_YOUTUBE_CLIENT_SECRET RCORD_OAUTH_REDDIT_CLIENT_ID RCORD_OAUTH_REDDIT_CLIENT_SECRET RCORD_OAUTH_REDDIT_USERNAME RCORD_OAUTH_EPIC_CLIENT_ID RCORD_OAUTH_EPIC_CLIENT_SECRET RCORD_OAUTH_BATTLENET_CLIENT_ID RCORD_OAUTH_BATTLENET_CLIENT_SECRET RCORD_OAUTH_BATTLENET_REGION RCORD_OAUTH_ROBLOX_CLIENT_ID RCORD_OAUTH_ROBLOX_CLIENT_SECRET RCORD_OAUTH_X_CLIENT_ID RCORD_OAUTH_X_CLIENT_SECRET RCORD_OAUTH_TIKTOK_CLIENT_KEY RCORD_OAUTH_TIKTOK_CLIENT_SECRET RCORD_OAUTH_ANILIST_CLIENT_ID RCORD_OAUTH_ANILIST_CLIENT_SECRET RCORD_OAUTH_BLUESKY_ENABLED RCORD_DNS_RESOLVER

## Fournisseurs ajoutés en J57

Chacun s’active seul, par ses variables ; sans elles, il n’apparaît pas dans la grille et le démarrage n’est pas bloqué. Une valeur mal formée de `RCORD_OAUTH_BLUESKY_ENABLED`, `RCORD_OAUTH_BATTLENET_REGION` ou `RCORD_OAUTH_REDDIT_USERNAME` arrête en revanche le démarrage, avec un message clair. Aucun n’a encore été essayé contre un vrai compte.

| Fournisseur | Où créer l’application | À savoir |
| --- | --- | --- |
| YouTube | Google Cloud : YouTube Data API v3 activée, identifiant OAuth « Application Web » | `youtube.readonly` est une portée sensible : en mode « En test », seuls les testeurs déclarés se connectent et le jeton expire au bout de 7 jours ; au-delà, vérification de Google. Un compte sans chaîne est refusé proprement. |
| Bluesky | rien : l’identifiant client est `{{origin}}/api/connections/bluesky/client-metadata.json` | `RCORD_OAUTH_BLUESKY_ENABLED=true`, `RCORD_OAUTH_ENC_KEY` et un `RCORD_PUBLIC_URL` en `https://` **joignable depuis Internet** : Bluesky télécharge lui-même ce document. Une instance limitée à un réseau privé ne convient pas. |
| Reddit | reddit.com/prefs/apps, type « web app » | Accès à l’API soumis à l’approbation de Reddit ; `RCORD_OAUTH_REDDIT_USERNAME` complète le User-Agent exigé. |
| Epic Games | Epic Developer Portal, client Epic Account Services | Avant la revue de marque d’Epic, seuls les membres de votre organisation se connectent. |
| Battle.net | develop.battle.net | Pas de revue ; `eu`, `us` et `apac` passent par `oauth.battle.net`. |
| Roblox | Creator Hub, OAuth 2.0 Apps | Identité du créateur vérifiée ; peu d’utilisateurs avant la revue de Roblox. |
| X | developer.x.com, OAuth 2.0 « Web App » | Vérifiez que votre offre d’API autorise `GET /2/users/me`. |
| TikTok | developers.tiktok.com, Login Kit | Ouverte au public après la revue de TikTok ; avant, seuls les comptes de test du bac à sable. |
| AniList | anilist.co/settings/developer | Pas de revue ; jeton d’un an sans renouvellement. |

Instagram (API Basic Display fermée par Meta le 4 décembre 2024) et Crunchyroll (aucune API ouverte) ne sont pas proposés ; AniList tient la place de l’anime.

## Ce que voit un membre

Dans Paramètres → Connexions, chaque compte relié offre « Actualiser », « Afficher les détails » (service, dates, interrupteur « Afficher les détails sur mon profil »), « Afficher sur mon profil » et « Déconnecter ». Spotify ajoute « Afficher Spotify comme statut ». Un compte tient 20 connexions au plus, dont 5 domaines.

## Sécurité du flux

- Le flux part de rcord : la réponse qui lance la connexion pose elle-même un cookie de liaison `HttpOnly; SameSite=Lax` et mène directement chez le fournisseur, sans ticket ni lien transférable. L’application de bureau, dont le navigateur n’a pas ce cookie, reçoit à la fin un code de 24 caractères à usage unique, accepté seulement par le compte qui a lancé le flux.
- Le `state` est signé (HMAC-SHA256), vaut 10 minutes, ne sert qu’une fois et est lié au compte, au fournisseur et au navigateur.
- La page de retour, sans script, refuse un `state` falsifié, expiré, rejoué ou venu d’un autre navigateur.
- PKCE `S256` pour tous les fournisseurs OAuth 2.0 ; l’adresse de retour vient seulement de `RCORD_PUBLIC_URL`.
- Les jetons (et la clé DPoP de Bluesky) sont chiffrés en AES-256-GCM, liés à leur colonne ; la table refuse une valeur en clair. Ils ne sont jamais renvoyés par l’API, journalisés ni exportés.
- Toute requête vers un fournisseur part en https sur le port 443, vers des adresses publiques épinglées, sans suivre de redirection.
- Débits : 10 lancements par 10 minutes et par compte, 6 actualisations par minute.

> [!NOTE] SEC-024 corrigé
> Jusqu’à J56, un lien de départ transmis pouvait relier le compte externe d’une autre personne ; depuis J57, une connexion ne se termine que dans le navigateur qui l’a lancée, ou par le code affiché à l’application de bureau du même compte.

## Exploitation

- Changer `RCORD_OAUTH_ENC_KEY` rend illisibles les jetons enregistrés : « Actualiser » répond alors `40095` et le membre doit relier son compte. Une restauration de sauvegarde exige la même clé.
- « Déconnecter » révoque d’abord le jeton chez le fournisseur quand c’est possible, puis efface la connexion. Spotify, Riot Games, Battle.net et AniList n’ont pas de révocation utilisable : le membre retire l’autorisation dans les réglages de son compte externe.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Seul le domaine est proposé, ou une note dit qu’aucun service n’est activé | `RCORD_PUBLIC_URL` est vide. |
| Steam est proposé, mais aucun fournisseur OAuth 2.0 ni Bluesky | `RCORD_OAUTH_ENC_KEY` est vide : sans elle, aucun jeton n’est gardé, donc aucun flux OAuth 2.0 n’est proposé. |
| Bluesky n’apparaît pas malgré `RCORD_OAUTH_BLUESKY_ENABLED=true` | `RCORD_PUBLIC_URL` n’est pas en `https://` ou la clé manque : le journal le dit au démarrage. |
| `redirect_uri_mismatch` ou « invalid redirect » chez le fournisseur | L’adresse déclarée diffère d’un caractère de celle du tableau : schéma, port, barre finale. Copiez-la telle quelle. |
| Le serveur refuse de démarrer | `RCORD_PUBLIC_URL` n’est pas une origine nue : `https://` obligatoire hors boucle locale, sans chemin, sans paramètre. |
| « Actualiser » répond `40095` | La clé de chiffrement a changé depuis la connexion du compte. |
