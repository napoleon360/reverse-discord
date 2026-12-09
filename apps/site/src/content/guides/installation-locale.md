---
title: Essai local sous Windows ou Linux
nav: Essai local
group: installer
order: 1
summary: Lancer rcord-server, rcord-voice et l’interface sur votre poste, sans domaine ni certificat.
---

Un essai local ne demande ni nom de domaine ni certificat : tout reste sur la boucle locale, seule exception à la règle « HTTPS partout » du serveur.

## Prérequis

- Rust stable (le fichier `rust-toolchain.toml` du dépôt choisit `stable`, version minimale déclarée 1.89). Aucune bibliothèque système n’est liée : SQLite est embarqué, DTLS et SRTP sont en Rust. Seul `aws-lc-sys` se compile en C ; sous Windows, MSVC suffit.
- Node.js et npm pour construire l’interface (`apps/desktop/ui`).
- Python 3.11 ou plus récent si vous voulez que Nex, le bot officiel, démarre avec l’instance.

## Étapes

### Sous Windows : le script fourni

1. Clonez le dépôt.

```bash
git clone https://github.com/paulmacur/reverse-discord.git
cd reverse-discord
```

2. Construisez l’interface une fois. Le script la sert si `apps\desktop\ui\dist\index.html` existe.

```powershell
cd apps\desktop\ui; npm ci; npx vite build; cd ..\..\..
```

3. Lancez le script de démarrage local depuis PowerShell.

```powershell
.\tools\scripts\run-local.ps1
```

Le script compile `rcord-server` et `rcord-voice` (profil de développement), tire cinq secrets de développement dans `data\dev-secrets.env`, pose l’environnement, prépare Nex (`bots\nex-rcord\run-nex.ps1 -Prepare`), puis lance l’instance sur le port 8080. Sans interface construite, il lance l’API seule et vous invite à démarrer `npm run dev` dans `apps\desktop\ui` (port 1420).

4. Ouvrez `http://127.0.0.1:8080` dans Chrome ou Edge et créez un compte.

| Option | Effet |
| --- | --- |
| `-Port <n>` | Change le port HTTP (8080 par défaut). |
| `-PublicHost <hôte>` | Change l’hôte annoncé (`127.0.0.1` par défaut). |
| `-DataDir <dossier>` | Place la base et les fichiers ailleurs que dans `data\`. |
| `-NoBuild` | Ne recompile pas. |
| `-NoNex` | Lance l’instance sans le bot officiel. |
| `-Check` | Attend que tout réponde, Nex compris, et dit si Stockfish est trouvé. |

> [!WARNING] Gardez `dev-secrets.env`
> `RCORD_TOTP_SECRET` chiffre les secrets de double authentification de la base. Si vous supprimez `data\dev-secrets.env` en gardant `data\rcord.db`, le serveur refuse de démarrer.

### À la main, sous Windows ou Linux

1. Compilez les binaires et l’interface.

```bash
cargo build --release -p rcord-server -p rcord-voice -p rcord-cli
cd apps/desktop/ui && npm ci && npx vite build
```

2. Posez l’environnement. Le serveur ne lit aucun fichier `.env` : les variables viennent du shell qui le lance.

```powershell
$env:DATABASE_URL = "sqlite://C:/rcord-dev/rcord.db?mode=rwc"
$env:RCORD_DATA_DIR = "C:\rcord-dev\data"
$env:RCORD_ATTACHMENT_DIR = "C:\rcord-dev\data\attachments"
$env:RCORD_VOICE_TOKEN_SECRET = "un-secret-de-trente-deux-caracteres-au-moins"
$env:RCORD_UI_DIR = "apps\desktop\ui\dist"
```

3. Lancez chaque binaire dans son terminal, avec les mêmes variables.

```powershell
.\target\release\rcord-voice.exe
.\target\release\rcord-server.exe
```

Sous Linux, remplacez `$env:NOM = "valeur"` par `export NOM=valeur`.

> [!WARNING] Ne lancez jamais le serveur sans `DATABASE_URL`
> Sans `DATABASE_URL`, `rcord-server` et `rcord-cli` ouvrent `sqlite://data/rcord.db` relatif au dossier courant, créent la base si elle manque et la migrent. Choisissez toujours `DATABASE_URL`, `RCORD_DATA_DIR` et `RCORD_ATTACHMENT_DIR`.

## Variables .env exactes

::env RCORD_HTTP_BIND DATABASE_URL RCORD_DATA_DIR RCORD_ATTACHMENT_DIR RCORD_UI_DIR RCORD_VOICE_TOKEN_SECRET RCORD_VOICE_BIND RCORD_VOICE_PUBLIC_ADDR RCORD_ALLOWED_ORIGINS

## Vérification

```bash
curl http://127.0.0.1:8080/health
```

La réponse est `ok`. Créez ensuite un premier compte en ligne de commande si vous préférez :

```bash
cargo run -p rcord-cli -- register alice 'motdepasse-long'
```

## Faire essayer l’instance par un tunnel HTTP

Avec `RCORD_UI_DIR`, le serveur sert l’interface et l’API sur un seul port : il suffit de partager ce port par un tunnel HTTPS (redirection de ports de VS Code ou équivalent).

- Le tunnel ne transporte pas l’UDP : le navigateur de l’invité bascule seul, après quatre secondes, sur le relais média par WebSocket du serveur (`/api/v1/voice/relay`). Le dock vocal affiche « Relais serveur ».
- Par le relais, la vidéo est limitée à 720p à environ 15 images par seconde, et le média traverse `rcord-server` sans chiffrement de bout en bout : seul le HTTPS du tunnel le protège.
- Tous les invités du tunnel sont vus comme la boucle locale : ils partagent une seule limite de débit.
- Si le gateway répond 403, ajoutez l’origine du tunnel à `RCORD_ALLOWED_ORIGINS`.

Ne laissez le tunnel ouvert que le temps de l’essai.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| La voix reste sur « connexion… » dans Chrome | Chrome n’émet pas vers un candidat `127.0.0.1`. Réglez `RCORD_VOICE_PUBLIC_ADDR=<ip du réseau local>:50000`. |
| L’interface de développement (port 1420) est refusée par CORS | Sans `RCORD_ALLOWED_ORIGINS`, la boucle locale est admise sur tout port. Si la variable est posée, ajoutez `http://localhost:1420`. |
| Erreur 4551 sous Windows (« Une stratégie de contrôle d’application a bloqué ce fichier ») | Reliez le binaire refusé : supprimez l’exécutable concerné dans `target` et recompilez. Ne touchez pas aux réglages de sécurité. |
| Pas de passkey en local | WebAuthn refuse les adresses IP. Ouvrez la page sur `http://localhost:8080` et posez `RCORD_PUBLIC_URL=http://localhost:8080`. Voir [Passkeys et QR Code](/guides/passkeys-qr). |
