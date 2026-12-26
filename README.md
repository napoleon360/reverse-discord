<div align="center">

# rcord

**Plateforme de discussion auto-hébergée, écrite en Rust : texte, voix, vidéo et partage d'écran sur votre propre matériel.**

Conçue pour tourner sur un **Raspberry Pi 4**, accessible depuis un simple navigateur ou une application de bureau Windows.

![Rust](https://img.shields.io/badge/Rust-1.91%2B-orange?logo=rust)
![Axum](https://img.shields.io/badge/API-Axum%200.8-blue)
![SQLite](https://img.shields.io/badge/BDD-SQLite%20WAL-003B57?logo=sqlite)
![WebRTC](https://img.shields.io/badge/M%C3%A9dia-WebRTC%20%28str0m%29-333)
![Tauri](https://img.shields.io/badge/Bureau-Tauri%202%20%2B%20Svelte%205-24C8DB?logo=tauri)
![Cible](https://img.shields.io/badge/Cible-Raspberry%20Pi%204%20(aarch64)-C51A4A?logo=raspberrypi)
![Licence](https://img.shields.io/badge/Licence-MIT-green)

</div>

---

## Sommaire

- [Présentation](#présentation)
- [Fonctionnalités](#fonctionnalités)
- [Architecture](#architecture)
- [Structure du dépôt](#structure-du-dépôt)
- [Pile technique](#pile-technique)
- [Démarrage rapide](#démarrage-rapide)
- [Configuration](#configuration)
- [Clients](#clients)
- [Déploiement en production](#déploiement-en-production)
- [Nex, le bot officiel](#nex-le-bot-officiel)
- [Développer pour rcord : SDK et API](#développer-pour-rcord--sdk-et-api)
- [Sécurité](#sécurité)
- [Tests et qualité](#tests-et-qualité)
- [Performances](#performances)
- [Documentation](#documentation)
- [Avancement et feuille de route](#avancement-et-feuille-de-route)
- [Contribuer](#contribuer)
- [Licence](#licence)

---

## Présentation

rcord est une plateforme de messagerie communautaire complète (serveurs, salons texte et vocaux, messages privés, rôles, modération, bots) que l'on héberge soi-même. Elle prend **Discord comme référence fonctionnelle** : chaque fonctionnalité vise à être complète et fidèle à son équivalent, jamais présente « pour la forme ».

Points clés :

- **Protocole indépendant.** REST, gateway WebSocket, voix et applications embarquées sont spécifiés dans [`docs/protocol/`](docs/protocol/). Aucun client ni serveur de ce dépôt ne se connecte aux services de Discord.
- **Léger.** Un monolithe modulaire en deux binaires Rust, sans Redis ni file de messages externe, avec une base SQLite en mode WAL. Objectif : moins de 300 Mo de mémoire pour l'ensemble sur un Pi 4.
- **Accessible partout.** Un lien HTTPS ouvert dans un navigateur suffit (interface web installable en PWA) ; une application de bureau Windows (Tauri) est également fournie, avec installateur et version portable.
- **Extensible.** API de bots, commandes slash, interactions, webhooks, automatisations sans code, applications embarquées, et SDK officiels en Python et TypeScript.

---

## Fonctionnalités

<details open>
<summary><b>Comptes et sécurité</b></summary>

- Inscription ouverte, sur invitation d'instance ou fermée ; mots de passe hachés en Argon2id.
- Double authentification TOTP avec codes de secours, **passkeys (WebAuthn)** et connexion par QR code.
- Sessions révocables, alertes de connexion (« C'était moi » / « Révoquer cette session »), comptes multiples.
- Export des données personnelles (RGPD), durées de conservation, page « Confidentialité & Données ».
- Connexions vérifiées : GitHub, Spotify, Twitch, Steam, Riot Games (OAuth).
</details>

<details open>
<summary><b>Serveurs, salons et rôles</b></summary>

- Serveurs, catégories et salons réorganisables par glisser-déposer ; dossiers de serveurs.
- Salons texte, vocaux, Conférence (stage), forums, annonces suivies, fils, salons « Rejoindre pour créer ».
- Rôles hiérarchiques, permissions et surcharges par salon, aperçu « voir en tant que rôle ».
- Liens d'invitation, écran d'accueil (onboarding), règlement et filtrage des nouveaux membres, modèles de serveur en JSON.
- Hub « Découvrir » pour trouver des serveurs publics.
</details>

<details open>
<summary><b>Messagerie</b></summary>

- Réponses, mentions résolues par le serveur, réactions, épingles, transfert, signets, non-lu manuel.
- Markdown enrichi, coloration du code, spoilers, horodatages dynamiques `<t:…>`.
- Pièces jointes avec URL signées, aperçus, galerie, messages vocaux ; images ré-encodées côté serveur.
- Emojis personnalisés, autocollants, GIF (bibliothèque locale ou fournisseur configurable), aperçus de liens et lecteur YouTube.
- Sondages, messages silencieux et éphémères, rappels, boîte de réception unifiée.
- Recherche plein texte, y compris dans les messages privés.
- Messages privés, groupes, amis et amis proches, **conversations secrètes chiffrées de bout en bout**, pièces jointes E2EE et sauvegarde de clés.
</details>

<details open>
<summary><b>Voix, vidéo et partage d'écran</b></summary>

- Relais média SFU WebRTC (ICE-lite, DTLS-SRTP) sur un seul port UDP, avec repli pair-à-pair, relais WebSocket et TURN facultatif.
- Audio Opus en trames de 20 ms, détection de la voix, suppression de bruit locale, appuyer-pour-parler.
- Caméra et partage d'écran en simulcast, jusqu'à 60 images/s, avec le son du système ; flux multiples, mode cinéma, aperçu des directs.
- Appels chiffrés de bout en bout, au choix par salon vocal ou par conversation (expérimental).
- Appels privés, chuchotement ciblé, Replay vocal, soundboard et effets sonores.
- Modération vocale, volumes par utilisateur, overlay en jeu, qualité réseau en direct.
</details>

<details open>
<summary><b>Activités et divertissement</b></summary>

- Activités intégrées aux salons : échecs (bots de 400 à 2 400 Elo, Stockfish facultatif), Puissance 4, poker, Codenames, Petit Bac, dessin à deviner, quiz.
- Watch Together et tableau blanc collaboratif.
- Statistiques et résultats des activités, temps de jeu, cosmétiques de profil.
</details>

<details open>
<summary><b>Modération et administration</b></summary>

- Expulsion, bannissement, exclusion temporaire, sélection multiple et suppression groupée.
- Journal d'audit, signalements, AutoMod (anti-rafales, anti-raid).
- Panneau d'administration de l'instance (réservé à l'hôte), maintenance, sauvegarde et restauration, rapport de santé hebdomadaire.
- IA locale facultative pour l'instance.
</details>

<details open>
<summary><b>Personnalisation et confort</b></summary>

- Thèmes clair, sombre et « Midnight Glass », studio CSS, profils complets et profils par serveur, médias animés.
- Préférences de notification par serveur et par salon, « Ne pas déranger », sourdines temporaires.
- Palette de commandes, raccourcis personnalisables, accessibilité, interface mobile.
- Commandes intégrées au client : `/status`, `/note`, `/password`, `/diagnostics`, `/shrug`, `/tableflip`, `/unflip`, `/me`, `/spoiler`.
</details>

<details open>
<summary><b>Écosystème développeur</b></summary>

- Applications et bots, commandes slash et menus contextuels, boutons, menus, modales, réponses différées.
- Webhooks entrants, flux GitHub et RSS, automatisations sans code.
- Applications embarquées en iframe isolée, dialoguant par un pont `postMessage` authentifié.
- Bots capables de rejoindre les salons vocaux.
</details>

---

## Architecture

```mermaid
flowchart LR
    subgraph Clients
        W[Navigateur / PWA<br/>Svelte 5]
        D[Bureau Windows<br/>Tauri 2]
        C[rcord-cli]
        B[Bots<br/>SDK Python / TS]
    end

    subgraph Hôte["Raspberry Pi 4"]
        CA[Caddy<br/>TLS 1.3, HTTP/3]
        S[rcord-server<br/>REST + gateway WS]
        V[rcord-voice<br/>SFU WebRTC]
        DB[(SQLite WAL)]
        FS[[Pièces jointes]]
        N[Nex<br/>bot officiel]
    end

    W & D & C & B -- HTTPS / WSS --> CA
    CA --> S
    S --> DB
    S --> FS
    S -- canal de contrôle TCP signé --> V
    W & D -- UDP DTLS-SRTP --> V
    S -. lance et supervise .-> N
    N -- API des bots --> S
```

| Composant | Rôle |
| --- | --- |
| `rcord-server` | API REST (JSON) et gateway WebSocket ; authentification, permissions, messagerie, stockage, supervision de Nex. Sert aussi l'interface web statique. |
| `rcord-voice` | SFU WebRTC bâti sur `str0m` : ICE-lite, DTLS-SRTP, relais Opus sans décodage et vidéo simulcast sur un port UDP unique, piloté par `rcord-server`. |
| Caddy | Proxy inverse en production : TLS 1.3 (Let's Encrypt ou certificat Tailscale), HTTP/3, HSTS, en-têtes de sécurité, CSP. |
| SQLite | Base unique en mode WAL, migrations numérotées et immuables (`crates/rcord-db/migrations`). |

**Règles d'architecture**

- `rcord-proto` ne dépend d'aucune autre crate du workspace.
- `rcord-server` et `rcord-voice` ne partagent que `rcord-proto` et `rcord-common`.
- Le routage média n'alloue pas de mémoire à chaque paquet.
- Une migration publiée n'est jamais modifiée.

**Déroulé d'un appel vocal**

1. Le client appelle `POST /api/v1/voice/join` et reçoit le mode du salon (`sfu` ou `p2p`) avec un jeton vocal à usage unique.
2. En mode `sfu`, il envoie son offre SDP à `POST /api/v1/voice/sfu` ; le serveur la relaie au SFU par le canal de contrôle et renvoie la réponse.
3. Le client établit ICE puis DTLS-SRTP directement avec `rcord-voice`.
4. Le SFU relaie chaque trame Opus aux autres participants, en respectant micro coupé et sourdine.
5. Si le SFU est injoignable, le salon bascule en pair-à-pair, signalé par la gateway.

Détails : [`docs/architecture.md`](docs/architecture.md) et [`docs/protocol/voice.md`](docs/protocol/voice.md).

---

## Structure du dépôt

```text
reverse-discord/
├── crates/
│   ├── rcord-proto/          Types partagés : snowflakes, REST, gateway, voix, permissions
│   ├── rcord-common/         Configuration, journalisation, temps
│   ├── rcord-db/             SQLite WAL, dépôts (repos) et migrations SQL
│   ├── rcord-server/         API Axum, gateway WebSocket, stockage, auth, activités
│   ├── rcord-voice/          SFU WebRTC (str0m), simulcast, TWCC, bancs Criterion
│   ├── rcord-client-core/    Cœur client Rust : REST, gateway, audio, vidéo
│   └── rcord-cli/            Client en ligne de commande et outils d'administration
├── apps/
│   ├── desktop/
│   │   ├── src-tauri/        Coquille Tauri 2 (installateur NSIS, overlay vocal, passkeys)
│   │   └── ui/               Interface Svelte 5 + TypeScript (web et bureau)
│   └── site/                 Site officiel statique (SvelteKit) : vitrine, téléchargements, guides
├── bots/
│   └── nex-rcord/            Nex, bot communautaire officiel (Python)
├── sdk/
│   ├── python/               SDK rcord_bot pour Python 3.11+
│   ├── ts/                   SDK rcord-bot pour TypeScript / Node 22+
│   └── embedded-app/         SDK des applications embarquées
├── deploy/                   systemd, Caddy, Docker, ufw, sysctl, install-pi.sh
├── tools/
│   ├── loadtest/             Générateur de charge (rcord-loadtest)
│   ├── scripts/              Lancement local, déploiement, sauvegarde, build Windows
│   └── sounds/               Chaîne de génération des sons de l'interface
├── data/games/               Contenus des jeux (Codenames, Petit Bac, dessin, quiz)
├── benches/ · tests/e2e/     Bancs et tests de bout en bout
├── docs/                     Architecture, protocole, guides, audits, état du projet
├── ETAT_PROJET.md            Journal détaillé de l'état du projet, jalon par jalon
└── SECURITY.md               Politique et modèle de sécurité
```

---

## Pile technique

| Domaine | Technologies |
| --- | --- |
| Serveur | Rust 2021 (≥ 1.91), Tokio, Axum 0.8, Tower, SQLx 0.8 (SQLite), Tracing |
| Média | str0m 0.25 (WebRTC, ICE-lite, DTLS-SRTP), Opus, simulcast, TWCC |
| Cryptographie | Argon2, AES-GCM, HKDF/HMAC-SHA256, Ed25519, P-256, WebAuthn |
| Interface | Svelte 5, TypeScript, Vite 6 |
| Bureau | Tauri 2 (WebView2), installateur NSIS |
| Site | SvelteKit (`adapter-static`) |
| Bot et SDK | Python 3.11+ (bibliothèque standard), TypeScript sans dépendance d'exécution |
| Exploitation | Caddy, systemd, ufw, fail2ban, Docker (variante), Tailscale ou ACME |

---

## Démarrage rapide

### Prérequis

- [Rust](https://rustup.rs/) stable (1.91 ou plus récent ; `rust-toolchain.toml` installe `rustfmt` et `clippy`).
- [Node.js](https://nodejs.org/) 20 ou plus (22 recommandé) pour l'interface et les SDK.
- Python 3.11 ou plus pour Nex (facultatif), ainsi que `ffmpeg` pour la musique.
- Facultatif : [Stockfish](https://stockfishchess.org/) pour les bots d'échecs de haut niveau.

### Windows : script tout-en-un

```powershell
cd apps\desktop\ui; npm ci; npm run build; cd ..\..\..
.\tools\scripts\run-local.ps1
```

Le script compile `rcord-server` et `rcord-voice`, génère des secrets de développement dans `data\dev-secrets.env`, prépare et lance Nex, puis sert l'interface sur <http://127.0.0.1:8080>.

| Option | Effet |
| --- | --- |
| `-NoBuild` | Réutilise les binaires déjà compilés |
| `-NoNex` | Démarre sans le bot officiel |
| `-Port 9000` | Change le port HTTP |
| `-PublicHost <ip>` | Adresse annoncée aux clients pour la voix |
| `-DataDir <dossier>` | Dossier de données alternatif |
| `-Check` | Démarre, vérifie la santé de l'instance puis s'arrête |

> Conservez `data\dev-secrets.env` : `RCORD_TOTP_SECRET` scelle les secrets TOTP de la base, qui refuse ensuite de démarrer sans lui.

### Linux / macOS : lancement manuel

```bash
cp .env.example .env
mkdir -p data
cargo run -p rcord-voice          # terminal 1
cargo run -p rcord-server         # terminal 2
cargo run -p rcord-cli -- register alice 'motdepasse-long'
```

Pour l'interface en mode développement :

```bash
cd apps/desktop/ui
npm ci
npm run dev                       # http://localhost:1420
```

---

## Configuration

Le serveur se configure entièrement par variables d'environnement. Le modèle de développement est [`.env.example`](.env.example), celui de production [`deploy/rcord.env.example`](deploy/rcord.env.example).

| Variable | Rôle |
| --- | --- |
| `RCORD_HTTP_BIND` | Adresse d'écoute HTTP (`127.0.0.1:8080` derrière Caddy) |
| `RCORD_PUBLIC_HOST` / `RCORD_PUBLIC_URL` | Nom public de l'instance |
| `RCORD_ALLOWED_ORIGINS` | Origines autorisées (CORS), en `https://` en production |
| `RCORD_TRUSTED_PROXIES` / `RCORD_PROXY_SECRET` | Proxys de confiance et secret partagé avec Caddy |
| `DATABASE_URL`, `RCORD_DATA_DIR`, `RCORD_ATTACHMENT_DIR` | Base SQLite et stockage des fichiers |
| `RCORD_REGISTRATION_MODE` | `open`, `invite_only` ou `closed` |
| `RCORD_ADMIN_ALLOWLIST` | Comptes administrateurs de l'instance |
| `RCORD_VOICE_BIND`, `RCORD_VOICE_PUBLIC_ADDR`, `RCORD_VOICE_PUBLIC_PORT` | Port UDP du SFU et adresse annoncée |
| `RCORD_VOICE_CONTROL_BIND` / `RCORD_VOICE_CONTROL_ADDR` | Canal de contrôle serveur ↔ SFU |
| `RCORD_STUN_SERVERS`, `RCORD_TURN_URLS`, `RCORD_TURN_SECRET` | Traversée NAT (TURN facultatif) |
| `RCORD_VOICE_TOKEN_SECRET`, `RCORD_ATTACHMENT_URL_SECRET`, `RCORD_TOTP_SECRET`, `RCORD_METRICS_TOKEN`, `RCORD_OAUTH_ENC_KEY` | Secrets (générés automatiquement par les scripts d'installation) |
| `RCORD_SMTP_*` | Envoi de courriels |
| `RCORD_GIF_*` | Source des GIF |
| `RCORD_OAUTH_*` | Connexions vérifiées (GitHub, Spotify, Twitch, Steam, Riot) |
| `RCORD_STOCKFISH_PATH` | Moteur d'échecs pour les bots de haut niveau |
| `RUST_LOG` | Niveau de journalisation |

La référence complète se trouve dans [`docs/guide-admin.md`](docs/guide-admin.md).

---

## Clients

### Interface web

L'interface Svelte (`apps/desktop/ui`) est servie par `rcord-server` en fichiers statiques. Elle fonctionne dans tout navigateur récent, s'adapte au mobile et peut s'installer comme application (PWA). Aucun plugin ni installation n'est nécessaire.

### Application de bureau Windows

`apps/desktop/src-tauri` emballe la même interface dans Tauri 2 et y ajoute les fonctions natives : raccourcis globaux, overlay vocal en jeu, notifications natives, liens profonds, pont passkeys.

```powershell
.\tools\scripts\build-windows-installer.ps1
```

Le workflow [`release.yml`](.github/workflows/release.yml) publie automatiquement, à chaque tag `v*`, l'installateur NSIS (`rcord_*setup.exe`), une version portable `.zip` et un fichier `SHA256SUMS.txt`.

### Client en ligne de commande

`rcord-cli` sert aux tests d'intégration, aux vérifications manuelles de l'API et à l'administration (sauvegarde, restauration, purge, réglages de l'instance).

### Site officiel

`apps/site` est un site statique indépendant (vitrine, téléchargements, guides, FAQ), déployable sur Cloudflare Pages, GitHub Pages ou derrière Caddy. Voir [`apps/site/README.md`](apps/site/README.md).

---

## Déploiement en production

### Raspberry Pi 4 (méthode recommandée)

Cible : Raspberry Pi OS Lite 64 bits (Bookworm), Ethernet, systemd. HTTPS est obligatoire, selon l'un de ces deux modes :

| Mode | `RCORD_TLS_MODE` | Usage |
| --- | --- | --- |
| Public | `acme` | Nom de domaine pointant vers la box, ports 443 (TCP/UDP) et UDP média redirigés ; certificat Let's Encrypt automatique |
| Privé | `tailscale` | Instance joignable uniquement par le tailnet, certificat Tailscale renouvelé par un minuteur systemd |

Depuis le poste de développement (Git Bash, avec `cross` et Docker démarré) :

```bash
./tools/scripts/deploy-pi.sh pi@<adresse-du-pi>
```

Ce script compile `rcord-server`, `rcord-voice` et `rcord-cli` pour `aarch64-unknown-linux-gnu`, construit l'interface, copie le tout sur le Pi et y exécute `deploy/install-pi.sh`, qui :

- crée l'utilisateur système `rcord` et installe les fichiers dans `/opt/rcord` ;
- génère `/etc/rcord/rcord.env` (droits `0600`) avec des secrets aléatoires ;
- installe les unités systemd durcies (`ProtectSystem=strict`, `NoNewPrivileges`, filtre d'appels système) ;
- configure Caddy, les réglages réseau (`sysctl`), et sur demande le pare-feu `ufw` ;
- programme la sauvegarde quotidienne (`rcord-backup.timer`, 7 sauvegardes conservées).

Guides pas à pas : [`docs/mise-en-route-pi.md`](docs/mise-en-route-pi.md) (Tailscale) et [`docs/deploy-raspberry-pi.md`](docs/deploy-raspberry-pi.md).

### Docker

Une variante en deux conteneurs (`server` et `voice`, système de fichiers en lecture seule, aucune capacité) est fournie :

```bash
cd deploy/docker
docker compose up -d --build
```

### Sauvegarde et restauration

```bash
tools/scripts/backup.sh                     # via rcord-cli admin backup, avec rotation
sudo tools/scripts/restore.sh <dossier>     # arrête le service, restaure, redémarre
```

---

## Nex, le bot officiel

[`bots/nex-rcord`](bots/nex-rcord) contient **Nex**, le bot communautaire francophone de chaque instance. `rcord-server` crée son application, l'ajoute aux serveurs avec un rôle minimal, le lance et le supervise.

Nex fonctionne exclusivement par commandes slash et composants (boutons, menus, modales) et couvre :

- **Modération et sécurité** : casier, journal du staff, AutoMod, anti-raid, anti-nuke, captcha ;
- **Communauté** : accueil, panneaux de rôles, giveaways, événements, suggestions, anniversaires, vocaux temporaires, tickets ;
- **Engagement** : niveaux et XP avec cartes de rang, économie, boutique, bourse, casino, jeux et sondages ;
- **Musique et radio** dans les salons vocaux ;
- **Outils** : commandes personnalisées, salons de statistiques, thèmes de serveur, minuteurs, rappels, conversions, traduction.

```bash
python -m nex_rcord doctor     # vérifie l'environnement
python -m nex_rcord            # lance le bot
```

Documentation complète : [`bots/nex-rcord/README.md`](bots/nex-rcord/README.md).

---

## Développer pour rcord : SDK et API

| SDK | Langage | Points forts |
| --- | --- | --- |
| [`sdk/python`](sdk/python) | Python 3.11+ | Bibliothèque standard uniquement, `asyncio`, typé strict (`pyright --strict`) |
| [`sdk/ts`](sdk/ts) | TypeScript / Node 22+ | Aucune dépendance d'exécution, `fetch` et `WebSocket` natifs |
| [`sdk/embedded-app`](sdk/embedded-app) | TypeScript | Applications en iframe isolée, pont `postMessage` authentifié |

Les deux SDK de bots couvrent toute l'API : REST typé, gateway robuste, commandes slash et sous-commandes, menus contextuels, composants et modales, fichiers, messages privés, journal d'audit, cache local, cogs, et voix (Opus, Ogg, pont ffmpeg).

Exemple minimal en Python :

```python
import os
from rcord_bot import EmbedBuilder, Interaction, RcordBot, SlashCommandBuilder

bot = RcordBot(os.environ["RCORD_BOT_TOKEN"], "https://chat.example.org", sync_commands=True)

@bot.slash(SlashCommandBuilder("ping", "Mesure la latence"))
async def ping(interaction: Interaction) -> None:
    await interaction.reply(embeds=[EmbedBuilder("Pong !", color=0x5865F2)])

bot.run()
```

Spécifications du protocole :

| Document | Contenu |
| --- | --- |
| [`docs/protocol/rest-api.md`](docs/protocol/rest-api.md) | API REST complète |
| [`docs/protocol/gateway.md`](docs/protocol/gateway.md) | Gateway WebSocket : opcodes, événements, reprise |
| [`docs/protocol/voice.md`](docs/protocol/voice.md) | Signalisation et média vocal |
| [`docs/protocol/activities.md`](docs/protocol/activities.md) | Activités et applications embarquées |

---

## Sécurité

Résumé des mesures (détail dans [`SECURITY.md`](SECURITY.md)) :

- HTTPS obligatoire hors `localhost` ; TLS 1.3, HSTS, CSP stricte, CORS restreint aux origines déclarées.
- Mots de passe en Argon2id, sessions stockées hachées, TOTP, passkeys, alertes de connexion.
- Liens de pièces jointes signés en HMAC-SHA256 et limités dans le temps ; images ré-encodées côté serveur.
- Jetons vocaux à usage unique ; canal de contrôle du SFU signé.
- Administration de l'instance réservée à l'hôte ; `/metrics` fermé de l'extérieur.
- Applications embarquées en iframe sans `allow-same-origin`, sans accès aux jetons de l'utilisateur.
- Services systemd et conteneurs durcis ; audits de sécurité documentés dans [`docs/audit-securite.md`](docs/audit-securite.md).
- Dépendances surveillées par `cargo deny` et Dependabot.

Pour signaler une vulnérabilité, suivez la procédure décrite dans [`SECURITY.md`](SECURITY.md).

---

## Tests et qualité

La CI GitHub ([`ci.yml`](.github/workflows/ci.yml)) exécute à chaque push :

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo deny check
```

ainsi que les vérifications de types et les tests unitaires des SDK TypeScript, Python et des applications embarquées, et la suite de tests de Nex (`pyright` strict pour Linux et Windows).

Commandes utiles en local :

```bash
cargo test --workspace                       # tests Rust (unitaires, SQL réels, bout en bout)
cargo bench -p rcord-voice                   # bancs Criterion du routage média
cargo run -p rcord-loadtest -- --help        # générateur de charge
cd apps/desktop/ui && npm test               # tests de l'interface
cd bots/nex-rcord && python -m unittest discover -s tests -t .
```

Les tests de bout en bout démarrent un vrai serveur et de vrais clients WebRTC (`str0m`, DTLS-SRTP réel) pour la messagerie, la voix, le partage d'écran, la modération et la sécurité.

---

## Performances

Mesures relevées sur le poste de développement, en boucle locale (méthode, matériel et journaux bruts dans [`docs/benchmarks.md`](docs/benchmarks.md)) :

| Indicateur | Cible | Mesure |
| --- | --- | --- |
| Livraison d'un message, 100 connexions | ≤ 50 ms p95 | ~2,3 ms p95 |
| Connexions gateway simultanées | 200 | 200 tenues, aucune perte |
| Ouverture d'un salon de 10 000 messages | < 300 ms | ~6 ms (API) |
| Recherche sur 100 000 messages | < 200 ms p95 | 6 à 48 ms p95 |
| Relais vocal, 10 participants | sans perte | 0 perte, 1,4 ms p95 |
| Mémoire des deux binaires | < 300 Mo | ~131 Mio |
| Paquet JavaScript compressé | < 500 Kio | ~148 Kio |

> Ces chiffres ne valent pas mesure sur Raspberry Pi : la campagne équivalente sur le Pi est décrite dans `docs/benchmarks.md`.

---

## Documentation

| Document | Public |
| --- | --- |
| [`docs/guide-utilisateur.md`](docs/guide-utilisateur.md) | Utilisateurs |
| [`docs/guide-admin.md`](docs/guide-admin.md) | Administrateurs d'instance |
| [`docs/architecture.md`](docs/architecture.md) | Développeurs |
| [`docs/protocol/`](docs/protocol/) | Développeurs de clients et de bots |
| [`docs/cahier-des-charges.md`](docs/cahier-des-charges.md) | Exigences fonctionnelles et non fonctionnelles |
| [`docs/etat/`](docs/etat/) | Inventaire du code, carte du code, base de données, recettes |
| [`docs/parite/`](docs/parite/) | Fiches de parité fonctionnelle avec la référence |
| [`docs/benchmarks.md`](docs/benchmarks.md) | Méthode et résultats des mesures |
| [`docs/audit-securite.md`](docs/audit-securite.md) | Audit de sécurité |
| [`ETAT_PROJET.md`](ETAT_PROJET.md) | Journal détaillé, jalon par jalon |

---

## Avancement et feuille de route

Le projet avance par **jalons numérotés** (J1, J2, …), chacun documenté dans `ETAT_PROJET.md` et `docs/etat/`. La feuille de route s'étend jusqu'au jalon **J70**.

| Période | Contenu principal |
| --- | --- |
| J1 – J8 | Socle : comptes, serveurs, messagerie, voix SFU, partage d'écran, modération, sécurité, mesures |
| J9 – J30 | Parité étendue : appels privés, emojis, sondages, fils, forums, profils, E2EE, Watch Together, tableau blanc |
| J31 – J46 | Écosystème : bots, interactions, webhooks, automatisations, SDK, compte officiel, connexions vérifiées |
| J47 – J51 | Audits sécurité et UX, TURN, onboarding, API des bots v3, Nex devient bot officiel |
| J52 – J55 | Activités embarquées, jeux, statistiques, cosmétiques, compte v2 |
| J56 – J70 | Suite de la feuille de route |

Le serveur et le site sont déployés sur un Raspberry Pi 4 et accessibles publiquement.

---

## Contribuer

1. Créez une branche depuis `main`.
2. Respectez les conventions du dépôt :
   - `cargo fmt` et `cargo clippy -- -D warnings` sans avertissement ;
   - aucun commentaire ni code provisoire (stub) dans le code livré : le code doit se lire seul ;
   - toute fonctionnalité doit être complète et fidèle à la référence ;
   - une nouvelle migration SQL porte le numéro suivant ; une migration publiée n'est jamais modifiée ;
   - `rcord-proto` reste sans dépendance interne.
3. Ajoutez ou mettez à jour les tests et la documentation concernés (`docs/protocol/` pour tout changement de protocole).
4. Vérifiez que la CI passe, puis ouvrez une pull request.

---

## Licence

Distribué sous licence **MIT**. Voir [`LICENSE`](LICENSE).

rcord est un projet indépendant, sans lien avec Discord Inc. « Discord » est une marque de son propriétaire, citée uniquement comme référence fonctionnelle.
