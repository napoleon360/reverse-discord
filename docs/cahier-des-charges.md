# Cahier des charges

Source : *Plateforme de discussion en Rust (type Discord) sur Raspberry Pi 4* (10 nov. 2026).

Projet d’école : serveur auto-hébergé (texte, vocal, plus tard partage d’écran) sur Pi 4, protocole **propre** documenté dans `docs/protocol/`. Discord est une référence fonctionnelle, jamais un serveur cible.

## MVP

Comptes (Argon2id, sessions), serveurs + invitations, salons texte/voix, messages temps réel, vocal Opus, client bureau, TLS / DTLS-SRTP.

## Hors périmètre (MVP)

Mobile, fédération, bots, E2E (option V3), rôles fins (V2), pièces jointes (V2), recherche FTS5 (V3).

## Phases

0 Cadrage → 1 Socle API → 2 Gateway + client texte → 3 Voix → 4 Stream → 5 Durcissement → 6 Rapport.
