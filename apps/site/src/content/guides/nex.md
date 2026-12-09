---
title: Déployer et activer Nex
nav: Déployer Nex
group: nex
order: 1
summary: Le bot officiel se crée et se lance seul avec rcord-server. Ce qu’il faut installer, vérifier et savoir couper.
---

Nex est le bot officiel de chaque instance rcord : modération avec casier, sécurité, accueil, niveaux, économie, musique, tickets, communauté et outils. Il est écrit en Python avec le SDK `rcord_bot` du dépôt et ne répond qu’aux commandes slash et aux composants : il n’a pas de préfixe.

## Ce que fait `rcord-server` tout seul

1. **Désignation.** Sans bot désigné, il crée l’application « Nex », son compte robot et ses intents.
2. **Jeton.** Stocké haché en base ; en clair seulement dans `<RCORD_DATA_DIR>/official-bot/token` (fichier `0600`). Il n’apparaît dans aucun argument ni aucun journal.
3. **Serveurs.** Nex rejoint chaque serveur, existant ou nouveau, avec un rôle à son nom : voir les salons, écrire, joindre des fichiers, réagir, jamais administrateur. Un serveur qui l’expulse ne le revoit plus de lui-même.
4. **Lancement.** Une fois son écoute ouverte, il lance Nex, lui passe `RCORD_URL` et `RCORD_BOT_TOKEN` par l’environnement, le relance après un arrêt inattendu (1 s, puis le double, 5 min au plus) et l’arrête avec lui.

Nex porte le badge **OFFICIEL**. Il est le seul robot qui peut envoyer des fiches, des boutons et des fichiers en message privé.

## Prérequis

- Python 3.11 ou plus récent, avec son module `venv`.
- Les trois dépendances de `bots/nex-rcord/pyproject.toml` : `yt-dlp`, `Pillow` et `tzdata`. Les scripts du dépôt les installent seuls.
- ffmpeg pour la musique en ligne, le volume et les filtres : voir [Musique de Nex](/guides/nex-musique).

## Étapes

### Sous Windows ou en développement

```powershell
.\tools\scripts\run-local.ps1
```

Le script prépare l’environnement de Nex (`bots\nex-rcord\run-nex.ps1 -Prepare` : `.venv`, SDK du dépôt, dépendances), puis lance `rcord-server`, qui lance Nex. Ses données vont dans `data\nex`, son journal dans `data\nex-logs`. `-NoNex` lance l’instance sans lui.

### Sur un Raspberry Pi ou un serveur Linux (systemd)

1. Installez les paquets système, une fois.

```bash
sudo apt install python3-venv ffmpeg fonts-noto-cjk fonts-noto-color-emoji
```

2. Déployez : `deploy-pi.sh` emporte Nex, et `install-pi.sh` crée l’utilisateur `nex`, `/opt/nex-rcord/venv`, `/etc/nex-rcord/nex.env` et l’unité `nex-rcord.service`.

```bash
./tools/scripts/deploy-pi.sh pi@<ip-du-pi>
```

Sans `deploy-pi.sh`, depuis la racine du dépôt sur la machine :

```bash
sudo useradd --system --home-dir /opt/nex-rcord --shell /usr/sbin/nologin nex
sudo mkdir -p /opt/nex-rcord /etc/nex-rcord
sudo cp -r bots/nex-rcord/nex_rcord sdk/python/rcord_bot /opt/nex-rcord/
sudo python3 -m venv /opt/nex-rcord/venv
sudo /opt/nex-rcord/venv/bin/python -m pip install yt-dlp "Pillow>=12,<14" tzdata
sudo install -m 600 -o root -g root bots/nex-rcord/.env.example /etc/nex-rcord/nex.env
sudo cp bots/nex-rcord/deploy/nex-rcord.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable nex-rcord
sudo systemctl restart rcord-server
```

3. Dans `/etc/nex-rcord/nex.env`, laissez `NEX_TOKEN` vide et pointez l’instance locale.

```env
NEX_TOKEN=
NEX_INSTANCE_URL=http://127.0.0.1:8080
NEX_OWNER_IDS=<votre identifiant numérique>
```

Sous systemd, `rcord-server.service` garde `RCORD_OFFICIAL_BOT_AUTOSTART=0` : c’est `nex-rcord.service` qui fait tourner Nex, avec son utilisateur et ses limites. L’unité reçoit le jeton par `LoadCredential=` : l’utilisateur `nex` n’a aucun droit sur les données de rcord.

4. Sur chaque serveur, lancez `/config demarrage`, puis `/config diagnostic`.

### Permissions à relever selon les modules

Le rôle de départ de Nex est minimal. Chaque module demande ce qu’il utilise ; `/config diagnostic` nomme ce qui manque.

| Permission | Utilisée par |
| --- | --- |
| Gérer les messages | `/mod clear`, AutoMod |
| Gérer les salons | `/mod slowmode`, tickets, vocaux temporaires, salons de statistiques, thèmes |
| Gérer les permissions | `/mod lock`, `/mod unlock`, anti-raid, salons privés des tickets, vocaux temporaires |
| Déplacer des membres | Vocaux temporaires |
| Se connecter, Parler | Musique et radio |
| Gérer le serveur | Autoroles, captcha, règlement, panneaux de rôles, récompenses de niveau |
| Voir le journal d’audit | Anti-nuke |
| Expulser des membres | `/mod kick`, captcha échoué |
| Bannir des membres | `/mod ban`, `/mod unban`, `/mod softban` |
| Exclure temporairement | `/mod timeout`, paliers, AutoMod |

Placez le rôle de Nex au-dessus des rôles des membres qu’il doit sanctionner. Nex refuse toujours de sanctionner le propriétaire, un supérieur de l’auteur ou un membre placé au-dessus de lui.

## Variables .env exactes

Côté `rcord-server` :

::env RCORD_OFFICIAL_BOT_PROVISION RCORD_OFFICIAL_BOT_AUTOSTART RCORD_NEX_DIR

Côté Nex (`/etc/nex-rcord/nex.env`, ou `bots/nex-rcord/.env`) :

::nexenv NEX_TOKEN NEX_INSTANCE_URL NEX_ALLOW_INSECURE NEX_OWNER_IDS NEX_DATA_DIR NEX_LOG_DIR NEX_LOG_LEVEL NEX_BACKUP_HOURS NEX_PYTHON

## Vérification

```bash
sudo systemctl status nex-rcord
journalctl -u nex-rcord -n 50
cd /opt/nex-rcord && sudo -u nex env NEX_YTDLP_JS=aucun venv/bin/python -m nex_rcord doctor
```

`doctor` affiche la version de `yt-dlp`, de `Pillow`, de `tzdata` et de ffmpeg, sans se connecter à rcord. Dans rcord, `/ping` répond avec la latence de Nex et `/config diagnostic` vérifie ses intents et ses permissions, module par module.

Sonde de santé facultative : avec `HEALTHCHECK_PORT=8095` dans `nex.env`, Nex répond sur `http://127.0.0.1:8095/health`.

```bash
curl -fsS http://127.0.0.1:8095/health
```

## Gérer le bot officiel

| Commande | Effet |
| --- | --- |
| `rcord-cli admin official-bot show` | État en JSON : désignation, application, présence du fichier de jeton (jamais son contenu). |
| `rcord-cli admin official-bot set <application_id>` | Désigne une application existante ; le badge passe à son robot. |
| `rcord-cli admin official-bot clear` | Retire la désignation ; `rcord-server` ne recrée plus Nex de lui-même. |
| `rcord-cli admin official-bot rotate-token` | Nouveau jeton ; relancez ensuite `rcord-server` ou `nex-rcord.service`. |

Pour ne pas faire tourner Nex du tout :

```bash
sudo systemctl mask nex-rcord
```

Ajoutez `RCORD_OFFICIAL_BOT_PROVISION=0` à l’environnement de `rcord-server` pour ne pas créer l’application.

## Codes de sortie

| Code | Sens |
| --- | --- |
| 0 | Arrêt demandé (Ctrl+C, SIGTERM). |
| 1 | Erreur fatale : jeton refusé, instance injoignable de façon définitive. |
| 2 | Configuration invalide : jeton absent, adresse refusée, `.env` mal formé. L’unité systemd ne relance pas Nex. |
| 3 | Une autre copie tourne déjà, avec le même dossier de données ou le même jeton. L’unité réessaie toutes les 30 s, puis abandonne après cinq échecs. |

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Journal `the server runs without its official bot` | Python 3.11 ou le dossier de Nex manque : le serveur démarre quand même, sans Nex. |
| `nex-rcord.service` échoue au premier démarrage | Le jeton n’existe pas encore : l’unité réessaie 30 s plus tard. |
| Nex s’arrête avec le code 3 | Une seconde copie tourne. Arrêtez-la, puis `sudo systemctl reset-failed nex-rcord` et `sudo systemctl start nex-rcord`. |
| `the installed rcord_bot SDK is older than this Nex` | Le SDK copié à côté de Nex est trop ancien : recopiez `sdk/python/rcord_bot`. |
| Les autoroles ou le captcha échouent | Sur rcord, attribuer un rôle exige **Gérer le serveur**, et Nex doit détenir toutes les permissions du rôle qu’il donne. |
| Caractères remplacés par des cadres sur les cartes | Installez `fonts-noto-cjk` et `fonts-noto-color-emoji`. |

> [!NOTE] Non essayé sur un Pi
> D’après le README de Nex, l’installation automatique, la musique en ligne et la tenue en mémoire sous les limites de l’unité n’ont pas encore été essayées sur un vrai Raspberry Pi.
