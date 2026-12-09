---
title: Installer sur un serveur Linux x86_64
nav: Linux x86_64
group: installer
order: 4
summary: Compiler sur la machine, puis réutiliser les unités systemd, le Caddyfile et le fichier d’environnement du dépôt.
---

Le dépôt n’a pas de script dédié aux serveurs x86_64 : `install-pi.sh` attend des binaires déjà compilés à côté de lui. Sur un VPS ou un serveur Debian, compilez sur place puis installez les mêmes fichiers à la main. Les chemins ci-dessous sont ceux qu’attendent les unités systemd fournies.

## Prérequis

- Debian 12 ou équivalent, accès root, un nom de domaine qui pointe vers le serveur.
- Ports 443 (TCP et UDP) et 50000 (UDP) ouverts.
- Rust stable, Node.js 20 ou plus récent, un compilateur C (`build-essential`) pour `aws-lc-sys`.

## Étapes

1. Clonez et compilez.

```bash
git clone https://github.com/paulmacur/reverse-discord.git
cd reverse-discord
cargo build --release -p rcord-server -p rcord-voice -p rcord-cli
(cd apps/desktop/ui && npm ci && npx vite build)
```

2. Créez l’utilisateur système et les dossiers, comme le fait `install-pi.sh`.

```bash
sudo useradd --system --home-dir /opt/rcord --shell /usr/sbin/nologin rcord
sudo install -d -o root -g root -m 0755 /opt/rcord /opt/rcord/ui
sudo install -d -o root -g root -m 0700 /etc/rcord
sudo install -m 0755 target/release/rcord-server target/release/rcord-voice target/release/rcord-cli /opt/rcord/
sudo install -m 0755 tools/scripts/backup.sh tools/scripts/restore.sh /opt/rcord/
sudo cp -r apps/desktop/ui/dist/. /opt/rcord/ui/
```

3. Créez `/etc/rcord/rcord.env` depuis le modèle, puis remplissez-le. Le [générateur de rcord.env](/guides/variables#generateur) produit ce fichier avec votre domaine.

```bash
sudo install -o root -g root -m 0600 deploy/rcord.env.example /etc/rcord/rcord.env
sudo nano /etc/rcord/rcord.env
```

```env
RCORD_PUBLIC_HOST={{host}}
RCORD_PUBLIC_URL={{origin}}
RCORD_ALLOWED_ORIGINS={{origin}}
RCORD_TRUSTED_PROXIES=127.0.0.1,::1
RCORD_VOICE_PUBLIC_ADDR=<IP publique>:50000
```

Chaque secret vide se remplit avec `openssl rand -hex 32` : `RCORD_VOICE_TOKEN_SECRET`, `RCORD_ATTACHMENT_URL_SECRET`, `RCORD_TOTP_SECRET`, `RCORD_METRICS_TOKEN`, `RCORD_PROXY_SECRET`, `RCORD_OAUTH_ENC_KEY`.

4. Installez les unités systemd et les tampons UDP.

```bash
sudo install -m 0644 deploy/systemd/rcord-server.service deploy/systemd/rcord-voice.service /etc/systemd/system/
sudo install -m 0644 deploy/systemd/rcord-backup.service deploy/systemd/rcord-backup.timer /etc/systemd/system/
sudo install -m 0644 deploy/sysctl/99-rcord.conf /etc/sysctl.d/
sudo sysctl --system
sudo systemctl daemon-reload
sudo systemctl enable --now rcord-voice rcord-server rcord-backup.timer
```

5. Installez Caddy et son fichier : voir [Caddy et HTTPS](/guides/caddy-https).
6. Ouvrez le pare-feu : voir [Vocal, TURN et pare-feu](/guides/vocal-turn-pare-feu).
7. Nommez l’administrateur : voir [Premier administrateur](/guides/premier-admin).

> [!NOTE] Nex sous systemd
> `rcord-server.service` garde `RCORD_OFFICIAL_BOT_AUTOSTART=0` : le serveur ne lance pas Nex lui-même, c’est `nex-rcord.service` qui s’en charge. Suivez [Déployer Nex](/guides/nex) pour l’installer, ou masquez l’unité si vous n’en voulez pas.

## Variables .env exactes

::env RCORD_PUBLIC_HOST RCORD_PUBLIC_URL RCORD_ALLOWED_ORIGINS RCORD_TRUSTED_PROXIES RCORD_PROXY_SECRET RCORD_VOICE_PUBLIC_ADDR RCORD_VOICE_TOKEN_SECRET RCORD_TOTP_SECRET RCORD_ATTACHMENT_URL_SECRET RCORD_METRICS_TOKEN RCORD_OAUTH_ENC_KEY DATABASE_URL RCORD_DATA_DIR RCORD_ATTACHMENT_DIR

## Vérification

```bash
sudo systemctl status rcord-server rcord-voice
sudo journalctl -u rcord-server -n 50
curl -sI {{origin}}/health
```

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| Le serveur refuse de démarrer | Une variable est mal écrite : le message du journal nomme la variable et sa règle. Avec `RCORD_ENV=production`, un secret vide suffit à le bloquer. |
| 403 `40030` sur toutes les requêtes | Caddy n’envoie pas `X-Rcord-Proxy-Secret`, ou sa valeur diffère de `RCORD_PROXY_SECRET`. |
| Les fichiers anciens ne s’ouvrent plus après un redémarrage | `RCORD_ATTACHMENT_URL_SECRET` est vide : un secret aléatoire est tiré à chaque démarrage. |
