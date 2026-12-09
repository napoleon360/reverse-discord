---
title: Variables de rcord.env et générateur
nav: Variables et générateur
group: exploitation
order: 4
summary: Chaque variable lue par rcord-server, rcord-voice, rcord-cli et les scripts, avec son défaut, et un générateur de rcord.env.
---

`rcord-server` ne lit aucun fichier `.env` : ses variables viennent de l’environnement du processus. Sous systemd, c’est `EnvironmentFile=/etc/rcord/rcord.env` ; sous Docker, `env_file` ; en local, le shell ou `run-local.ps1`. Une valeur mal écrite empêche le démarrage, et le message nomme la variable et sa règle.

## Générateur de rcord.env {#generateur}

Choisissez un profil, cochez les modules, puis copiez ou téléchargez le fichier. Les secrets sont tirés dans votre navigateur, avec son générateur cryptographique : rien n’est envoyé, ce site n’a aucun serveur.

::widget env-generator

> [!WARNING] Protégez ce fichier
> `rcord.env` contient tous les secrets de l’instance. Installez-le avec `sudo install -o root -g root -m 0600 rcord.env /etc/rcord/rcord.env`, et gardez une copie de `RCORD_TOTP_SECRET` et de `RCORD_OAUTH_ENC_KEY` hors de la machine.

## Référence filtrable {#reference}

Les défauts sont ceux du code. Le fichier modèle du dépôt est `deploy/rcord.env.example`.

::widget env-reference

## Variables de Nex {#nex}

Nex lit son propre fichier : `/etc/nex-rcord/nex.env` sous systemd, `bots/nex-rcord/.env` ailleurs. `rcord-server` lui transmet aussi les variables `NEX_*` de son environnement, sauf `NEX_TOKEN`.

::nexenv *

## Règles communes aux secrets

- Un secret vaut 32 octets au moins : `openssl rand -hex 32` en donne 64 caractères.
- Avec `RCORD_ENV=production`, le serveur refuse de démarrer sans secrets forts, même sur la boucle locale.
- `RCORD_PROXY_SECRET` et `RCORD_METRICS_TOKEN` acceptent 32 à 512 caractères ASCII imprimables.
- `RCORD_VOICE_TOKEN_SECRET` doit être identique pour `rcord-server` et `rcord-voice`.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Le serveur refuse de démarrer | Lisez la dernière ligne du journal : elle nomme la variable fautive et sa règle. |
| Une variable de `rcord.env` est ignorée en local | Le serveur ne lit pas de fichier : exportez les variables dans le shell, ou passez par `run-local.ps1`. |
| La double authentification refuse de s’activer (503) | Ni `RCORD_TOTP_SECRET` ni `RCORD_VOICE_TOKEN_SECRET` n’est posé. |
| `RCORD_INITIAL_ADMIN` n’a aucun effet | Cette variable n’existe plus : voir [Premier administrateur](/guides/premier-admin). |
