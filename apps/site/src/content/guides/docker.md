---
title: Déployer avec Docker Compose
nav: Docker Compose
group: installer
order: 3
summary: Deux conteneurs durcis, server et voice, sur un réseau pont privé, avec Caddy sur l’hôte.
---

`deploy/docker/docker-compose.yml` place `rcord-server` et `rcord-voice` dans deux conteneurs construits depuis les sources. Caddy reste sur l’hôte et termine TLS.

> [!WARNING] État réel de ce chemin
> D’après le guide d’administration du dépôt, ce fichier Compose est écrit mais n’a pas été construit sur le poste de développement, où Docker n’est pas installé. Vérifiez la sortie de `docker compose config` avant de vous y fier.

## Prérequis

- Docker avec Compose 2.24 ou plus récent (le fichier utilise `env_file` avec `required: false`).
- Caddy installé sur l’hôte, et un nom de domaine qui pointe vers lui.
- Le port 443 (TCP et UDP) et le port média 50000 (UDP) joignables.

Le fichier de construction s’appelle `Dockerfile.arm64`, mais il ne fixe aucune architecture : l’image se construit pour celle de l’hôte (`rust:1-bookworm` pour la compilation, `debian:bookworm-slim` pour l’exécution).

## Étapes

1. Clonez le dépôt et créez le fichier `.env` à sa racine. Seul Docker Compose lit ce fichier ; le serveur, lui, ne lit jamais de `.env`.

```bash
git clone https://github.com/paulmacur/reverse-discord.git
cd reverse-discord
cp .env.example .env
```

2. Renseignez au minimum ces lignes dans `.env`.

```env
RCORD_PUBLIC_HOST={{host}}
RCORD_PUBLIC_URL={{origin}}
RCORD_ALLOWED_ORIGINS={{origin}}
RCORD_VOICE_PUBLIC_ADDR=<IP publique>:50000
RCORD_VOICE_TOKEN_SECRET=<openssl rand -hex 32>
RCORD_PROXY_SECRET=<openssl rand -hex 32>
RCORD_TOTP_SECRET=<openssl rand -hex 32>
RCORD_ATTACHMENT_URL_SECRET=<openssl rand -hex 32>
```

3. Construisez et démarrez.

```bash
docker compose -f deploy/docker/docker-compose.yml up -d --build
```

4. Installez le `Caddyfile` sur l’hôte en remplaçant `{$RCORD_PROXY_SECRET}` par la même valeur que dans `.env` : voir [Caddy et HTTPS](/guides/caddy-https).

## Ce que pose le fichier Compose

| Réglage | Valeur |
| --- | --- |
| Réseau | Pont privé `172.31.250.0/24`, passerelle `172.31.250.1` déclarée proxy de confiance. |
| API | Publiée sur `127.0.0.1:8080` de l’hôte seulement. |
| Média | `50000/udp` publié tel quel. |
| Canal de contrôle | `voice:50001`, jamais publié. |
| Données | Volume `rcord-data`, monté sur `/opt/rcord/data`. |
| Durcissement | Racine en lecture seule, `/tmp` en `tmpfs`, `cap_drop: ALL`, `no-new-privileges`, 1 Go pour le serveur, 512 Mo pour le SFU. |

## Variables .env exactes

::env RCORD_PUBLIC_HOST RCORD_PUBLIC_URL RCORD_ALLOWED_ORIGINS RCORD_VOICE_PUBLIC_ADDR RCORD_VOICE_TOKEN_SECRET RCORD_PROXY_SECRET RCORD_TRUSTED_PROXIES RCORD_VOICE_CONTROL_ADDR

## Vérification

```bash
docker compose -f deploy/docker/docker-compose.yml ps
docker compose -f deploy/docker/docker-compose.yml logs server
curl -sI {{origin}}/health
```

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| `curl http://127.0.0.1:8080` répond 403 `40030` depuis l’hôte | C’est voulu. Le conteneur voit l’hôte arriver par la passerelle `172.31.250.1`, qui n’est pas la boucle locale : passez par l’adresse HTTPS de Caddy, ou lancez la commande dans le conteneur. |
| Toutes les requêtes reçoivent 403 `40030` derrière Caddy | `RCORD_PROXY_SECRET` est vide ou diffère de la ligne `header_up` du `Caddyfile`. |
| `/metrics` est illisible depuis l’hôte | L’image ne contient pas `curl` et le port ne répond pas en clair : ajoutez un bloc HTTPS dédié dans Caddy, restreint par `remote_ip`, qui relaie `/metrics` avec le jeton. |
| Nex ne démarre pas | L’image ne contient pas Python : le serveur l’écrit dans son journal (`the server runs without its official bot`). Lancez Nex à part, voir [Déployer Nex](/guides/nex). |
