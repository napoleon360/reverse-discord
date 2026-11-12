# Déploiement sur Raspberry Pi 4

État : fichiers écrits et relus au jalon J6, **jamais exécutés sur un Pi**. Sur le poste de développement (Windows), seuls ont été vérifiés : la syntaxe des scripts (`bash -n`), la lecture des fichiers YAML et TOML, `cargo deny check`, et la cohérence des variables d’environnement avec le code. Caddy, systemd, ufw, Docker et la compilation croisée n’ont pas tourné.

Système visé : Raspberry Pi OS Lite 64 bits (Debian 12 ou plus), Ethernet, alimentation 5 V 3 A, dissipateur et ventilateur, nom de domaine public pointant vers la box, redirection du port 443 (TCP et UDP) et du port média UDP (50000 par défaut) vers le Pi.

## Fichiers

| Fichier | Rôle |
| --- | --- |
| `tools/scripts/deploy-pi.sh` | sur le PC : compile `rcord-server`, `rcord-voice`, `rcord-cli` pour `aarch64-unknown-linux-gnu` (`cross`), construit l’interface (`npm ci`, `vite build`), retire les fins de ligne CRLF des fichiers texte, copie le tout dans `/tmp/rcord-deploy` sur le Pi et y lance `install-pi.sh` |
| `deploy/install-pi.sh` | sur le Pi, en root : utilisateur système `rcord`, binaires et scripts dans `/opt/rcord`, interface dans `/opt/rcord/ui`, fichier d’environnement `/etc/rcord/rcord.env` (créé au premier passage avec des secrets tirés de `/dev/urandom`, droits `0600 root:root`), unités systemd, réglages réseau, Caddyfile avec le domaine, pare-feu sur demande |
| `deploy/rcord.env.example` | variables de production : écoute HTTP sur `127.0.0.1:8080` (seul Caddy y accède), base et fichiers dans `/var/lib/rcord`, `RCORD_ALLOWED_ORIGINS`, secrets à remplir |
| `deploy/systemd/rcord-server.service`, `rcord-voice.service` | services durcis (`ProtectSystem=strict`, `NoNewPrivileges`, aucune capacité, filtre d’appels système `@system-service`, `UMask=0077`) ; le serveur écrit seulement dans `/var/lib/rcord` (`StateDirectory`, `0700`) ; redémarrage automatique ; le SFU redémarre seul sans couper le texte |
| `deploy/systemd/rcord-backup.service`, `rcord-backup.timer` | sauvegarde quotidienne à 3 h 30 (± 15 min, rattrapée après une coupure) par `backup.sh`, 7 sauvegardes gardées |
| `tools/scripts/backup.sh` | `rcord-cli admin backup`, contrôle du dossier produit, rotation (`RCORD_BACKUP_KEEP`), copie facultative ailleurs (`RCORD_BACKUP_COPY_TO`) |
| `tools/scripts/restore.sh` | en root : arrête `rcord-server`, lance `rcord-cli admin restore <dossier> --yes` sous l’utilisateur `rcord`, redémarre le service (il reste arrêté si la restauration échoue) |
| `deploy/caddy/Caddyfile` | TLS 1.3 seulement, certificats Let’s Encrypt automatiques, HTTP/3, compression, en-têtes de sécurité, `/api/*`, `/gateway` et `/health` vers `127.0.0.1:8080`, `/metrics` fermé de l’extérieur (404), interface statique avec sa CSP |
| `deploy/ufw-rules.sh` | refuse tout en entrée sauf SSH (limité en débit), 443 TCP et UDP, et le port média UDP ; `RCORD_ALLOW_HTTP=1` ouvre aussi le port 80 (défi ACME HTTP-01 et redirection), fermé par défaut : Caddy obtient alors son certificat par TLS-ALPN-01 sur le port 443 |
| `deploy/docker/docker-compose.yml` | variante Docker : `server` et `voice` dans deux conteneurs sur le réseau privé `172.31.250.0/24` ; le canal de contrôle passe par `RCORD_VOICE_CONTROL_ADDR=voice:50001` (nom du service, résolu à chaque connexion) et `RCORD_VOICE_CONTROL_BIND=0.0.0.0:50001` (non publié) ; le port média UDP est publié tel quel ; l’API n’écoute que sur `127.0.0.1:8080` de l’hôte ; la passerelle du réseau (`172.31.250.1`) est déclarée proxy de confiance |

## Procédure

1. Sur le Pi : `sudo apt install caddy ufw`, accès SSH par clé, puis dans `/etc/ssh/sshd_config` `PasswordAuthentication no` et `PermitRootLogin no` ; `sudo apt install fail2ban` (jail `sshd` par défaut). Ces trois réglages ne sont pas automatisés.
2. Sur le PC : `./tools/scripts/deploy-pi.sh pi@<ip>`. Le premier passage crée `/etc/rcord/rcord.env` et s’arrête.
3. Sur le Pi, compléter `/etc/rcord/rcord.env` : `RCORD_PUBLIC_HOST` (domaine), `RCORD_ALLOWED_ORIGINS=https://<domaine>`, `RCORD_VOICE_PUBLIC_ADDR=<IP publique>:50000` (adresse annoncée aux navigateurs par le SFU ; sans elle, c’est l’IP locale du Pi, injoignable depuis Internet).
4. Sur le PC : `./tools/scripts/deploy-pi.sh pi@<ip> --firewall` (installe, applique le pare-feu, démarre `rcord-voice`, `rcord-server`, le minuteur de sauvegarde et recharge Caddy).
5. Premier administrateur, après s’être inscrit : `sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin promote <nom>'`, ou `RCORD_INITIAL_ADMIN=<nom>` dans le fichier d’environnement puis `sudo systemctl restart rcord-server`.

Sauvegarde à la main : `sudo systemctl start rcord-backup.service` ; les dossiers vont dans `/var/lib/rcord/backups/rcord-<horodatage>/`. Restauration : `sudo /opt/rcord/restore.sh /var/lib/rcord/backups/rcord-<horodatage> --yes` (le dossier doit être lisible par l’utilisateur `rcord`).

Mise à jour : relancer `deploy-pi.sh` ; au démarrage, `rcord-server` copie la base avant toute migration (`backups/pre-migration-…`). La migration `0012` (J6) supprime toutes les sessions existantes, qui étaient stockées en clair : chacun doit se reconnecter une fois.

## Variables propres au déploiement

- `RCORD_ALLOWED_ORIGINS` : origines admises par CORS, séparées par des virgules. Vide : seulement `localhost`, `127.0.0.1`, `[::1]` (tout port) et les origines Tauri, ce qui suffit quand l’interface est servie par Caddy sur le même domaine que l’API.
- `RCORD_TRUSTED_PROXIES` : proxys dont on lit `X-Forwarded-For` et `X-Forwarded-Proto`, en plus de la boucle locale (adresses ou plages CIDR). Vide avec Caddy sur le Pi ; `172.31.250.1` avec Docker.
- `RCORD_VOICE_CONTROL_ADDR` (serveur) : `ip:port` ou `nom:port` du canal de contrôle du SFU, vide pour désactiver le SFU. `RCORD_VOICE_CONTROL_BIND` (SFU) : adresse d’écoute de ce canal, à garder sur la boucle locale ou un réseau privé (le canal est signé mais pas chiffré).
- `RCORD_VOICE_PUBLIC_ADDR` (SFU) : `ip:port` annoncé dans la réponse SDP.

## Non fait, non vérifié

Déploiement réel, certificats, HTTP/3, pare-feu, durcissement systemd sur le noyau du Pi, minuteur de sauvegarde, restauration sur le Pi, compilation croisée (dont `aws-lc-sys` pour `aarch64`), image Docker, test de charge (`rcord-loadtest`), mesures de latence et de chiffrement du SFU sur le Pi.

Compilation seule depuis le PC : `./tools/scripts/cross-build.sh`.
