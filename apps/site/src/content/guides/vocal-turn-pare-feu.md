---
title: Vocal, SFU, TURN et pare-feu
nav: Vocal, TURN, pare-feu
group: reseau
order: 1
summary: Les ports exacts de rcord-voice, l’adresse annoncée aux navigateurs, coturn en option et les règles ufw du dépôt.
---

Le vocal de rcord ne dépend d’aucun service tiers. `rcord-voice` est un relais média maison (SFU WebRTC, ICE-lite, DTLS-SRTP, bâti sur `str0m`) que `rcord-server` pilote par un canal de contrôle local. rcord n’utilise ni LiveKit ni serveur média externe.

## Les trois chemins du média

| Chemin | Quand | Chiffrement |
| --- | --- | --- |
| SFU `rcord-voice` | Cas normal : `RCORD_VOICE_TOKEN_SECRET` posé, port UDP joignable. | DTLS-SRTP entre chaque navigateur et le SFU. |
| Pair-à-pair | Le serveur ne joint pas le SFU, ou le secret vocal est vide. | DTLS-SRTP de navigateur à navigateur. |
| Relais WebSocket (`/api/v1/voice/relay`) | L’UDP ne passe pas : le navigateur bascule seul après 4 s (8 s si TURN est configuré). | HTTPS seulement : le média traverse `rcord-server` en clair. Vidéo limitée à 720p, environ 15 images par seconde. |

Avec un serveur TURN auto-hébergé, un quatrième chemin s’ajoute : WebRTC relayé par coturn, qui garde DTLS-SRTP et traverse les réseaux stricts.

## Ports exacts

| Port | Protocole | Service | À ouvrir |
| --- | --- | --- | --- |
| 443 | TCP et UDP | Caddy : HTTPS, WebSocket du gateway, HTTP/3 | Oui |
| 50000 | UDP | `rcord-voice`, média (`RCORD_VOICE_BIND`) | Oui |
| 80 | TCP | Caddy : redirection vers HTTPS | Facultatif (`RCORD_ALLOW_HTTP=1` pour `ufw-rules.sh`) |
| 22 | TCP | SSH, limité en débit (`RCORD_SSH_PORT`) | Selon votre accès |
| 8080 | TCP | `rcord-server` (`RCORD_HTTP_BIND`) | Jamais : boucle locale |
| 50001 | TCP | Canal de contrôle du SFU (`RCORD_VOICE_CONTROL_BIND`) | Jamais : boucle locale |
| 3478 | UDP et TCP | coturn | Seulement avec TURN |
| 5349 | TCP | coturn en TLS | Seulement avec TURN |
| 49152-65535 | UDP | Plage de relais de coturn | Seulement avec TURN |

## Prérequis

- `rcord-server` et `rcord-voice` installés sur la même machine (ou reliés par un réseau privé).
- L’adresse IP publique de la machine, ou son adresse Tailscale.
- Sur une box : la redirection du port UDP 50000 vers la machine.

## Étapes

1. Posez le même secret vocal pour les deux services.

```env
RCORD_VOICE_TOKEN_SECRET=<openssl rand -hex 32>
RCORD_VOICE_BIND=0.0.0.0:50000
RCORD_VOICE_CONTROL_BIND=127.0.0.1:50001
RCORD_VOICE_CONTROL_ADDR=127.0.0.1:50001
RCORD_VOICE_PUBLIC_PORT=50000
```

2. Annoncez une adresse joignable. Sans cette ligne, le SFU annonce l’IP de l’interface par défaut, souvent une adresse privée.

```env
RCORD_VOICE_PUBLIC_ADDR=<IP publique>:50000
```

3. Ouvrez le pare-feu avec le script du dépôt, qui refuse tout en entrée sauf SSH (limité), 443 en TCP et UDP, et le port média.

```bash
sudo bash deploy/ufw-rules.sh
```

Le script lit le port média dans `RCORD_VOICE_PUBLIC_PORT`, puis dans `/etc/rcord/rcord.env`, sinon 50000. `RCORD_UFW_INTERFACE=tailscale0` restreint les ouvertures à une interface.

4. Redémarrez les deux services.

```bash
sudo systemctl restart rcord-voice rcord-server
```

### Ajouter un relais TURN (coturn)

1. Installez coturn, puis activez-le en posant `TURNSERVER_ENABLED=1` dans `/etc/default/coturn`.

```bash
sudo apt install coturn
```

2. Écrivez `/etc/turnserver.conf`. Gardez toute la liste `denied-peer-ip` : elle empêche qu’un client se serve de coturn pour joindre votre réseau privé ou l’adresse de métadonnées d’un hébergeur.

```ini
listening-port=3478
tls-listening-port=5349
fingerprint
use-auth-secret
static-auth-secret=<le même secret que RCORD_TURN_SECRET>
realm={{host}}
cert=/etc/coturn/tls/fullchain.pem
pkey=/etc/coturn/tls/privkey.pem
no-cli
no-multicast-peers
denied-peer-ip=0.0.0.0-0.255.255.255
denied-peer-ip=10.0.0.0-10.255.255.255
denied-peer-ip=100.64.0.0-100.127.255.255
denied-peer-ip=127.0.0.0-127.255.255.255
denied-peer-ip=169.254.0.0-169.254.255.255
denied-peer-ip=172.16.0.0-172.31.255.255
denied-peer-ip=192.0.0.0-192.0.0.255
denied-peer-ip=192.168.0.0-192.168.255.255
denied-peer-ip=198.18.0.0-198.19.255.255
denied-peer-ip=240.0.0.0-255.255.255.255
denied-peer-ip=::1
denied-peer-ip=::ffff:0.0.0.0-::ffff:255.255.255.255
denied-peer-ip=64:ff9b::-64:ff9b::ffff:ffff
denied-peer-ip=fc00::-fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff
denied-peer-ip=fe80::-febf:ffff:ffff:ffff:ffff:ffff:ffff:ffff
allowed-peer-ip=<adresse annoncée par le SFU>
total-quota=100
user-quota=12
```

3. Déclarez le relais à rcord, puis redémarrez `rcord-server`.

```env
RCORD_TURN_URLS=turn:{{host}}:3478?transport=udp,turns:{{host}}:5349?transport=tcp
RCORD_TURN_SECRET=<openssl rand -hex 32, recopié dans static-auth-secret>
RCORD_TURN_TTL_SECS=86400
```

Le secret partagé ne quitte jamais le serveur : chaque `POST /voice/join` reçoit un identifiant éphémère `<expiration>:<compte>` et son mot de passe `base64(HMAC-SHA1(secret, identifiant))`, le schéma `use-auth-secret` de coturn.

## Variables .env exactes

::env RCORD_VOICE_TOKEN_SECRET RCORD_VOICE_TOKEN_TTL_SECS RCORD_VOICE_BIND RCORD_VOICE_CONTROL_BIND RCORD_VOICE_CONTROL_ADDR RCORD_VOICE_PUBLIC_ADDR RCORD_VOICE_PUBLIC_PORT RCORD_STUN_SERVERS RCORD_TURN_URLS RCORD_TURN_SECRET RCORD_TURN_TTL_SECS RCORD_UFW_INTERFACE

## Vérification

- Rejoignez un salon vocal depuis deux réseaux différents, puis ouvrez l’onglet « Connexion » du dock vocal : il indique le chemin emprunté (SFU, pair-à-pair, « Relais serveur » ou « via TURN (UDP|TCP|TLS) »).
- Interrogez le SFU en marche : la commande affiche en JSON ses salons, participants et débits estimés.

```bash
sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; RUST_LOG=off runuser -u rcord -- /opt/rcord/rcord-voice status'
```

## Optimiser sur un Raspberry Pi 4

- `deploy/sysctl/99-rcord.conf` agrandit les tampons UDP (`net.core.rmem_max` et `wmem_max` à 26 214 400).
- `rcord-voice.service` tourne avec `Nice=-10` : le média passe avant le reste.
- Reliez le Pi en Ethernet : le Wi-Fi ajoute de la gigue.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| La voix reste sur « connexion… », le texte marche | Le SFU annonce une adresse injoignable : réglez `RCORD_VOICE_PUBLIC_ADDR`, jamais `127.0.0.1` pour un navigateur, et ouvrez le port UDP. |
| Tous les salons passent en pair-à-pair | Le serveur ne joint pas le SFU : `RCORD_VOICE_CONTROL_ADDR`, `RCORD_VOICE_CONTROL_BIND` ou `RCORD_VOICE_TOKEN_SECRET` diffèrent, ou le secret est vide. |
| Le SFU paraît injoignable avec `localhost:50001` | `localhost` peut donner `::1` d’abord : écrivez `127.0.0.1:50001`. |
| Rien ne passe sur un réseau d’entreprise ou d’école | L’UDP est bloqué. Sans TURN, le navigateur bascule sur le relais WebSocket ; avec coturn en `turns:` sur le port 443, le média passe par lui. |
| Le serveur refuse de démarrer après l’ajout de TURN | `RCORD_TURN_URLS` est posé sans `RCORD_TURN_SECRET`, ou l’inverse. |
| Rien ne bascule sur le relais | Il manque WebCodecs au navigateur : essayez Chrome ou Edge récents. |
