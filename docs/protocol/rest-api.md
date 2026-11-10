# API REST

Préfixe `/api/v1`. JSON. Authentification : `Authorization: Bearer <token>` (session opaque en base, révocable).

| Méthode | Chemin | Auth |
| --- | --- | --- |
| POST | `/auth/register` | non |
| POST | `/auth/login` | non |
| POST | `/auth/logout` | oui |
| GET | `/users/me` | oui |
| GET/POST | `/guilds` | oui |
| GET | `/guilds/{id}` | oui |
| GET/POST | `/guilds/{id}/channels` | oui |
| GET/POST | `/channels/{id}/messages` | oui |
| PATCH/DELETE | `/channels/{id}/messages/{id}` | oui |
| POST | `/guilds/{id}/invites` | oui |
| POST | `/invites/{code}` | oui |
| POST | `/voice/join` | oui |
| GET | `/health` | non |

Mots de passe : Argon2id. Identifiants : snowflakes (`rcord-proto::ids`).
