# rcord

Plateforme de discussion auto-hébergée en Rust (salons texte et vocal), pensée pour un **Raspberry Pi 4**. Discord sert de référence fonctionnelle ; le protocole est **indépendant** et documenté dans `docs/protocol/`. Aucun client ni serveur de ce dépôt ne se connecte aux services Discord.

## Workspace

| Crate | Rôle |
| --- | --- |
| `rcord-proto` | Types partagés (snowflakes, REST, gateway, voix, permissions) |
| `rcord-common` | Config, logs, temps |
| `rcord-db` | SQLite WAL + migrations |
| `rcord-server` | API axum + gateway WebSocket |
| `rcord-voice` | Relais média SFU (UDP) |
| `rcord-client-core` | Cœur client Rust |
| `rcord-cli` | Client de test |
| `rcord-desktop` | Coquille Tauri 2 (`apps/desktop`) |
| `rcord-loadtest` | Charge WebSocket |

## Démarrage local

```bash
cp .env.example .env
mkdir -p data
cargo run -p rcord-server
cargo run -p rcord-voice
cargo run -p rcord-cli -- register alice 'motdepasse-long'
```

Client bureau : `apps/desktop/ui` (Svelte) + `apps/desktop/src-tauri`.

## Déploiement Pi

Voir `docs/deploy-raspberry-pi.md` et `tools/scripts/cross-build.sh`.

## Site web

`apps/site` contient le site officiel : vitrine, page de téléchargement et guides d’installation. C’est un projet Vite, Svelte et TypeScript autonome, entièrement statique, sans lien avec `apps/desktop/ui`.

```bash
cd apps/site
npm ci
npm run build
npm run preview
```

Le site se déploie tel quel sur Cloudflare Pages, GitHub Pages (`SITE_BASE=/reverse-discord/`) ou derrière Caddy (`deploy/caddy/Caddyfile.site`). Voir `apps/site/README.md`.
