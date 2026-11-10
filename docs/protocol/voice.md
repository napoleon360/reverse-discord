# Voix et média

Le serveur HTTP ne transporte pas l’audio. Il émet un jeton et l’endpoint UDP du SFU.

1. `POST /api/v1/voice/join` → `{ endpoint, token, guild_id, channel_id }`.
2. Client WebRTC vers `rcord-voice` : ICE-lite, un seul port UDP (défaut 50000).
3. DTLS-SRTP. Codec audio : Opus 48 kHz, trames 10–20 ms, FEC + DTX.
4. Le SFU recopie les paquets RTP par SSRC, sans transcodage.
5. Vidéo (V2+) : H.264 matériel côté émetteur, simulcast, TWCC / NACK / PLI.

Le protocole n’est pas celui de Discord : aucune connexion aux services Discord.
