---
title: Connexions de comptes tiers
nav: Vue d’ensemble
group: oauth
order: 1
summary: Les six connexions vérifiées de rcord, leurs adresses de retour exactes et le socle commun à poser avant tout fournisseur.
---

Une connexion affiche sur le profil d’un membre un compte externe prouvé par le service lui-même, jamais saisi à la main. Le code de `rcord-server` en connaît six, et pas une de plus.

## Les six fournisseurs du code

| Fournisseur | Méthode | Portées demandées | Variables | Guide |
| --- | --- | --- | --- | --- |
| GitHub | OAuth 2.0, PKCE `S256` | aucune (profil public) | `RCORD_OAUTH_GITHUB_CLIENT_ID`, `RCORD_OAUTH_GITHUB_CLIENT_SECRET` | [GitHub](/guides/oauth-github) |
| Spotify | OAuth 2.0, PKCE `S256`, sans secret | `user-read-private user-read-currently-playing` | `RCORD_OAUTH_SPOTIFY_CLIENT_ID` | [Spotify](/guides/oauth-spotify) |
| Twitch | OAuth 2.0, secret client | aucune (profil public) | `RCORD_OAUTH_TWITCH_CLIENT_ID`, `RCORD_OAUTH_TWITCH_CLIENT_SECRET` | [Twitch](/guides/oauth-twitch) |
| Steam | OpenID 2.0 | sans objet | `RCORD_OAUTH_STEAM_CLIENT_SECRET` | [Steam](/guides/oauth-steam) |
| Riot Games | Riot Sign On, OAuth 2.0, PKCE `S256` | `openid offline_access` | `RCORD_OAUTH_RIOT_CLIENT_ID`, `RCORD_OAUTH_RIOT_CLIENT_SECRET`, `RCORD_OAUTH_RIOT_REGION` | [Riot Games](/guides/oauth-riot) |
| Domaine | DNS TXT ou fichier `.well-known` | sans objet | `RCORD_DNS_RESOLVER` (hors Linux) | [Domaine](/guides/connexion-domaine) |

rcord n’a pas de connexion Discord, Google, YouTube, Xbox ni PlayStation : un fournisseur absent de ce tableau n’existe pas dans le code.

## Adresses de retour pour votre instance

L’adresse de retour est toujours `<RCORD_PUBLIC_URL>/api/v1/connections/<fournisseur>/callback`. Avec le domaine saisi dans la barre de contexte :

| Fournisseur | Adresse de retour exacte |
| --- | --- |
| GitHub | `{{origin}}/api/v1/connections/github/callback` |
| Spotify | `{{origin}}/api/v1/connections/spotify/callback` |
| Twitch | `{{origin}}/api/v1/connections/twitch/callback` |
| Steam | `{{origin}}/api/v1/connections/steam/callback` |
| Riot Games | `{{origin}}/api/v1/connections/riot/callback` |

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

4. Testez dans Paramètres → Connexions : une tuile configurée propose « Connecter », une tuile sans identifiants affiche « Non configuré ».

## Variables .env exactes

::env RCORD_PUBLIC_URL RCORD_OAUTH_ENC_KEY RCORD_OAUTH_GITHUB_CLIENT_ID RCORD_OAUTH_GITHUB_CLIENT_SECRET RCORD_OAUTH_SPOTIFY_CLIENT_ID RCORD_OAUTH_TWITCH_CLIENT_ID RCORD_OAUTH_TWITCH_CLIENT_SECRET RCORD_OAUTH_STEAM_CLIENT_SECRET RCORD_OAUTH_RIOT_CLIENT_ID RCORD_OAUTH_RIOT_CLIENT_SECRET RCORD_OAUTH_RIOT_REGION RCORD_DNS_RESOLVER

## Ce que voit un membre

Dans Paramètres → Connexions, chaque compte relié offre « Actualiser », « Afficher sur mon profil », « Afficher les détails sur mon profil » et « Déconnecter ». Spotify ajoute « Afficher Spotify comme statut ». Un compte tient 20 connexions au plus, dont 5 domaines.

## Sécurité du flux

- Le flux part de rcord avec un ticket d’une minute, puis une page de départ pose un cookie de liaison `HttpOnly; SameSite=Lax`.
- Le `state` est signé (HMAC-SHA256), vaut 10 minutes, ne sert qu’une fois et est lié au compte, au fournisseur et au navigateur.
- La page de retour, sans script, refuse un `state` falsifié, expiré, rejoué ou venu d’un autre navigateur.
- Les jetons sont chiffrés en AES-256-GCM ; la table refuse une valeur en clair. Ils ne sont jamais renvoyés par l’API ni journalisés.
- Débits : 10 lancements par 10 minutes et par compte, 6 actualisations par minute.

> [!WARNING] Limite connue, encore ouverte
> Une connexion lancée depuis rcord ouvre une page de départ que n’importe quel navigateur peut terminer : c’est la limite SEC-024 de l’audit de sécurité du dépôt, toujours ouverte. Ne lancez une connexion que depuis votre propre appareil.

## Exploitation

- Changer `RCORD_OAUTH_ENC_KEY` rend illisibles les jetons enregistrés : « Actualiser » répond alors `40095` et le membre doit relier son compte. Une restauration de sauvegarde exige la même clé.
- « Déconnecter » efface les jetons du serveur. Pour retirer aussi l’autorisation chez le fournisseur, le membre la révoque dans les réglages de son compte externe.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Toutes les tuiles affichent « Non configuré » | `RCORD_PUBLIC_URL` est vide. |
| GitHub, Spotify, Twitch et Riot restent « Non configuré », Steam marche | `RCORD_OAUTH_ENC_KEY` est vide : sans elle, aucun jeton n’est gardé, donc aucun flux OAuth 2.0 n’est proposé. |
| `redirect_uri_mismatch` ou « invalid redirect » chez le fournisseur | L’adresse déclarée diffère d’un caractère de celle du tableau : schéma, port, barre finale. Copiez-la telle quelle. |
| Le serveur refuse de démarrer | `RCORD_PUBLIC_URL` n’est pas une origine nue : `https://` obligatoire hors boucle locale, sans chemin, sans paramètre. |
| « Actualiser » répond `40095` | La clé de chiffrement a changé depuis la connexion du compte. |
