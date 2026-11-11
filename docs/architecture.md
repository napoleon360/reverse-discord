# Architecture rcord

Monolithe modulaire, aucun Redis ni file externe. Deux binaires Rust sur le Raspberry Pi 4 :

| Binaire | Rôle |
| --- | --- |
| `rcord-server` | API REST (HTTPS/JSON) + gateway WebSocket |
| `rcord-voice` | SFU WebRTC (`str0m`, ICE-lite, DTLS-SRTP) sur un port UDP : relais Opus sans décodage, piloté par `rcord-server` sur un canal TCP signé |

Le client de bureau (Tauri 2 + Svelte) et `rcord-cli` parlent le même protocole (`rcord-proto`).

## Règles

- `rcord-proto` ne dépend d’aucune autre crate du workspace.
- `rcord-server` et `rcord-voice` ne partagent que `rcord-proto` et `rcord-common`.
- Le routage média (`rtp_router.rs` et les tampons du moteur `engine.rs`) n’alloue pas à chaque paquet ; le déchiffrement et le rechiffrement SRTP de `str0m`, si.
- Les migrations SQL sont numérotées et immuables après publication.

## Appel vocal

1. Le client appelle `POST /api/v1/voice/join` ; le serveur répond le mode du salon (`sfu` ou `p2p`) et un jeton vocal à usage unique.
2. En mode `sfu`, le client envoie son offre SDP à `POST /api/v1/voice/sfu` ; `rcord-server` la relaie à `rcord-voice` par le canal de contrôle et rend la réponse (ICE-lite, un candidat hôte, empreinte DTLS).
3. Le navigateur établit ICE puis DTLS-SRTP avec `rcord-voice` sur son port UDP unique.
4. L’audio Opus part en trames de 20 ms ; le SFU déchiffre chaque trame, la relaie vers les autres participants non sourds si l’émetteur n’est pas muet, et la rechiffre pour chacun.
5. Sans SFU joignable, le salon passe en pair-à-pair entre navigateurs, signalé par la gateway. Détails : `docs/protocol/voice.md`.

## Pièces jointes

1. `POST /api/v1/uploads` écrit le fichier par morceaux dans `RCORD_ATTACHMENT_DIR` (`<id>_upload`), sans le garder en mémoire, et en retient les 512 premiers octets.
2. Le type est déduit de ces octets (`storage/media.rs`). Une image PNG, JPEG, WebP ou GIF est décodée puis ré-encodée dans un `spawn_blocking`, deux traitements au plus à la fois ; le résultat (`<id>`) et sa miniature (`<id>_tj` ou `<id>_tp`) remplacent le fichier reçu. Les autres fichiers sont simplement renommés.
3. L’envoi reste « en attente » en base jusqu’à ce qu’un message le cite dans `attachment_ids` ; une tâche de fond supprime au bout de 24 heures ceux qui ne l’ont jamais été.
4. Les fichiers sont servis par `GET /api/v1/attachments/{id}/download` sur présentation d’une signature HMAC-SHA256 à durée limitée (`storage/signed_url.rs`), délivrée seulement à qui a accès au message.

## Cible Pi 4

- Raspberry Pi OS Lite 64 bits, Ethernet Gigabit, systemd.
- Mémoire serveur &lt; 300 Mo, SQLite WAL, pièces jointes sur disque (V2).
- Compilation croisée `aarch64-unknown-linux-gnu` (cross / cargo-zigbuild).
