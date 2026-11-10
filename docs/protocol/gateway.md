# Gateway WebSocket

URL : `GET /gateway` (WSS derrière Caddy).

| Opcode | Nom | Sens |
| --- | --- | --- |
| 0 | Dispatch | S → C |
| 1 | Heartbeat | bidirectionnel |
| 2 | Identify | C → S (`token`) |
| 3 | Presence Update | C → S |
| 4 | Voice State Update | C → S |
| 6 | Resume | C → S (`session_id`, `seq`) |
| 7 | Reconnect | S → C |
| 9 | Invalid Session | S → C |
| 10 | Hello | S → C (`heartbeat_interval`) |
| 11 | Heartbeat ACK | S → C |

Trame JSON : `{ "op", "d", "s", "t" }`. `s` est le numéro de séquence pour la reprise.

Événements dispatch MVP : `READY`, `MESSAGE_CREATE`.
