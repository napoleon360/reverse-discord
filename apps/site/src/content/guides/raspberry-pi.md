---
title: Installer sur un Raspberry Pi 4
nav: Raspberry Pi 4
group: installer
order: 2
summary: Compilation croisée ARM64, install-pi.sh, systemd, Caddy et pare-feu, en deux passages de deploy-pi.sh.
---

rcord est pensé pour un Raspberry Pi 4. Le dépôt fournit la compilation croisée, un script d’installation, les unités systemd, le `Caddyfile` et les règles de pare-feu.

> [!WARNING] État réel de ce chemin
> D’après la fiche d’état du dépôt, `install-pi.sh`, `deploy-pi.sh`, les unités systemd, le `Caddyfile`, `ufw-rules.sh` et la compilation croisée sont écrits et relus, mais n’ont pas encore tourné sur un vrai Pi. Seule leur syntaxe a été vérifiée. Votre premier déploiement est donc aussi un essai : gardez la sortie complète des scripts.

## Prérequis

- Raspberry Pi 4 sous Raspberry Pi OS Lite 64 bits (Debian 12 ou plus récent), relié en Ethernet.
- Un nom HTTPS : soit un nom de domaine public qui pointe vers votre box, soit le nom `*.ts.net` d’un tailnet Tailscale.
- Sur la box, en mode domaine public : redirection des ports 443 (TCP et UDP) et du port média 50000 (UDP) vers le Pi.
- Sur le poste qui déploie : Git Bash (ou un shell bash), `ssh` et `scp`, Rust, `cargo install cross --locked`, Docker démarré (`cross` compile dans un conteneur), Node.js 20 ou plus récent.

## Étapes

1. Préparez le Pi.

```bash
sudo apt install caddy ufw python3-venv ffmpeg
```

Passez SSH en clé seule : dans `/etc/ssh/sshd_config`, `PasswordAuthentication no` et `PermitRootLogin no`, puis `sudo apt install fail2ban`. Ces réglages ne sont pas automatisés.

2. Lancez un premier déploiement depuis votre poste, à la racine du dépôt.

```bash
./tools/scripts/deploy-pi.sh pi@<ip-du-pi>
```

Le script compile `rcord-server`, `rcord-voice` et `rcord-cli` pour `aarch64-unknown-linux-gnu`, construit l’interface, copie le tout dans `/tmp/rcord-deploy` sur le Pi et y lance `sudo bash install-pi.sh`. Ce premier passage crée `/etc/rcord/rcord.env` (droits `0600 root:root`) avec des secrets tirés de `/dev/urandom`, puis s’arrête.

3. Complétez `/etc/rcord/rcord.env` sur le Pi.

```env
RCORD_TLS_MODE=acme
RCORD_PUBLIC_HOST={{host}}
RCORD_ALLOWED_ORIGINS={{origin}}
RCORD_PUBLIC_URL={{origin}}
RCORD_VOICE_PUBLIC_ADDR=<IP publique>:50000
RCORD_REGISTRATION_MODE=invite_only
```

`install-pi.sh` refuse `chat.example.org`, `127.0.0.1` et tout ce qui n’est pas un nom nu dans `RCORD_PUBLIC_HOST`. Sans `RCORD_VOICE_PUBLIC_ADDR`, le SFU annonce l’IP locale du Pi, injoignable depuis Internet.

4. Relancez avec le pare-feu.

```bash
./tools/scripts/deploy-pi.sh pi@<ip-du-pi> --firewall
```

Ce second passage crée l’utilisateur système `rcord`, installe binaires et scripts dans `/opt/rcord`, l’interface dans `/opt/rcord/ui`, les unités systemd et `/etc/sysctl.d/99-rcord.conf` (tampons UDP), écrit `/etc/caddy/Caddyfile` (droits `0640 root:caddy`, il contient le secret du proxy), recharge Caddy, applique `ufw-rules.sh`, puis démarre `rcord-voice`, `rcord-server` et `rcord-backup.timer`. Il installe aussi Nex dans `/opt/nex-rcord` et Stockfish s’il manque.

5. Créez le premier compte et nommez l’administrateur : voir [Premier administrateur](/guides/premier-admin).

### Variante : instance réservée à un tailnet Tailscale

1. Dans la console Tailscale, page **DNS** : activez **MagicDNS**, puis **Enable HTTPS** dans la section des certificats. Les noms des machines sont alors publiés dans le registre public de transparence des certificats.
2. Sur le Pi, relevez le nom complet (`tailscale status --self`) et l’adresse (`tailscale ip -4`).
3. Dans `/etc/rcord/rcord.env` :

```env
RCORD_TLS_MODE=tailscale
RCORD_PUBLIC_HOST=pi.tailnet-1234.ts.net
RCORD_ALLOWED_ORIGINS=https://pi.tailnet-1234.ts.net
RCORD_VOICE_PUBLIC_ADDR=<IP Tailscale>:50000
RCORD_UFW_INTERFACE=tailscale0
```

`install-pi.sh` exige alors `tailscale` et `openssl`, obtient le certificat par `rcord-tailscale-cert.service` et active son minuteur quotidien. Un certificat `tailscale cert` vaut 90 jours et Tailscale ne le renouvelle pas : le minuteur le refait à moins de 30 jours de l’échéance, mais le suivi reste à votre charge.

```bash
systemctl list-timers rcord-tailscale-cert.timer
openssl x509 -enddate -noout -in /etc/caddy/tls/rcord.crt
```

## Variables .env exactes

::env RCORD_TLS_MODE RCORD_PUBLIC_HOST RCORD_PUBLIC_URL RCORD_ALLOWED_ORIGINS RCORD_TRUSTED_PROXIES RCORD_PROXY_SECRET RCORD_VOICE_PUBLIC_ADDR RCORD_UFW_INTERFACE RCORD_DB_MMAP_MB RCORD_REGISTRATION_MODE RCORD_ADMIN_ALLOWLIST

## Les unités systemd installées

| Unité | Rôle |
| --- | --- |
| `rcord-server.service` | Utilisateur `rcord`, `EnvironmentFile=/etc/rcord/rcord.env`, `Restart=always`, écriture dans `/var/lib/rcord` seulement, `ProtectSystem=strict`, `NoNewPrivileges`, `MemoryMax=1G`, `TasksMax=512`. |
| `rcord-voice.service` | Même durcissement, `Nice=-10`, `MemoryMax=512M`, `TasksMax=256`. Le redémarrer coupe les appels en cours, pas le texte. |
| `nex-rcord.service` | Nex, utilisateur `nex`, lié à `rcord-server.service`, jeton lu par `LoadCredential=`. |
| `rcord-backup.timer` | Sauvegarde quotidienne à 3 h 30, 7 sauvegardes gardées. |
| `rcord-tailscale-cert.timer` | Mode `tailscale` seulement : contrôle quotidien du certificat. |

## Vérification

```bash
sudo systemctl status rcord-server rcord-voice
sudo journalctl -u rcord-server -f
curl -sI {{origin}}/health
```

Depuis un autre poste, ouvrez `{{origin}}` : l’écran de connexion s’affiche. Le port 8080 et le port de contrôle 50001 ne doivent répondre à aucune autre machine.

## Régler la mémoire sur un Pi de 1 ou 2 Go

- Baissez `RCORD_DB_MMAP_MB` (128 par défaut) : c’est la part de la base projetée en mémoire par connexion SQLite.
- Gardez Stockfish borné : chaque calcul tourne avec `Threads 1` et `Hash 16`, deux calculs au plus en même temps.
- Nex tourne sous `MemoryHigh=384M` et `MemoryMax=512M`.

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| La compilation croisée échoue | Docker n’est pas démarré, ou `aws-lc-sys` ne se compile pas pour `aarch64` : gardez la sortie et ouvrez un ticket sur le dépôt. |
| `set RCORD_PUBLIC_HOST to the HTTPS host name` | `RCORD_PUBLIC_HOST` vaut encore `chat.example.org` ou `127.0.0.1`. |
| `nex-rcord.service` échoue au premier démarrage | Normal : le jeton n’existe pas encore. L’unité réessaie 30 s plus tard, quand `rcord-server` l’a écrit. |
| La voix ne passe pas depuis l’extérieur | `RCORD_VOICE_PUBLIC_ADDR` manque ou le port UDP 50000 n’est pas redirigé. Voir [Vocal, TURN et pare-feu](/guides/vocal-turn-pare-feu). |
