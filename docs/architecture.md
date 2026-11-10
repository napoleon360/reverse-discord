# Architecture rcord

Monolithe modulaire, aucun Redis ni file externe. Deux binaires Rust sur le Raspberry Pi 4 :

| Binaire | Rôle |
| --- | --- |
| `rcord-server` | API REST (HTTPS/JSON) + gateway WebSocket |
| `rcord-voice` | SFU UDP : relais RTP sans décodage |

Le client de bureau (Tauri 2 + Svelte) et `rcord-cli` parlent le même protocole (`rcord-proto`).

## Règles

- `rcord-proto` ne dépend d’aucune autre crate du workspace.
- `rcord-server` et `rcord-voice` ne partagent que `rcord-proto` et `rcord-common`.
- Le chemin média (`rtp_router.rs`) n’alloue pas le corps des paquets.
- Les migrations SQL sont numérotées et immuables après publication.

## Appel vocal

1. Le client envoie « rejoindre le salon » à la gateway / `POST /api/v1/voice/join`.
2. Le serveur répond avec l’adresse UDP du SFU et un jeton à usage unique.
3. Le client négocie WebRTC (SDP, ICE-lite, DTLS) avec `rcord-voice`.
4. L’audio Opus part en trames de 10–20 ms ; le relais les redistribue par SSRC.

## Cible Pi 4

- Raspberry Pi OS Lite 64 bits, Ethernet Gigabit, systemd.
- Mémoire serveur &lt; 300 Mo, SQLite WAL, pièces jointes sur disque (V2).
- Compilation croisée `aarch64-unknown-linux-gnu` (cross / cargo-zigbuild).
