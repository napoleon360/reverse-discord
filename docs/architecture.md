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

## Pièces jointes

1. `POST /api/v1/uploads` écrit le fichier par morceaux dans `RCORD_ATTACHMENT_DIR` (`<id>_upload`), sans le garder en mémoire, et en retient les 512 premiers octets.
2. Le type est déduit de ces octets (`storage/media.rs`). Une image PNG, JPEG, WebP ou GIF est décodée puis ré-encodée dans un `spawn_blocking`, deux traitements au plus à la fois ; le résultat (`<id>`) et sa miniature (`<id>_tj` ou `<id>_tp`) remplacent le fichier reçu. Les autres fichiers sont simplement renommés.
3. L’envoi reste « en attente » en base jusqu’à ce qu’un message le cite dans `attachment_ids` ; une tâche de fond supprime au bout de 24 heures ceux qui ne l’ont jamais été.
4. Les fichiers sont servis par `GET /api/v1/attachments/{id}/download` sur présentation d’une signature HMAC-SHA256 à durée limitée (`storage/signed_url.rs`), délivrée seulement à qui a accès au message.

## Cible Pi 4

- Raspberry Pi OS Lite 64 bits, Ethernet Gigabit, systemd.
- Mémoire serveur &lt; 300 Mo, SQLite WAL, pièces jointes sur disque (V2).
- Compilation croisée `aarch64-unknown-linux-gnu` (cross / cargo-zigbuild).
