# Déploiement sur Raspberry Pi 4

État : fichiers écrits et relus au jalon J6, **jamais exécutés sur un Pi**. Sur le poste de développement (Windows), seuls ont été vérifiés : la syntaxe des scripts (`bash -n`), la lecture des fichiers YAML et TOML, `cargo deny check`, et la cohérence des variables d’environnement avec le code. Caddy, systemd, ufw, Docker et la compilation croisée n’ont pas tourné.

Système visé : Raspberry Pi OS Lite 64 bits (Debian 12 ou plus), Ethernet, alimentation 5 V 3 A, dissipateur et ventilateur. Depuis J15, HTTPS est obligatoire (aucun client n’accepte plus `http://` hors `localhost` et `127.0.0.1`) : soit un certificat Tailscale (`RCORD_TLS_MODE=tailscale`, MagicDNS et HTTPS Certificates activés dans la console, instance joignable par le tailnet), soit un nom de domaine public pointant vers la box, avec redirection du port 443 (TCP et UDP) et du port média UDP (50000 par défaut) vers le Pi (`RCORD_TLS_MODE=acme`). Détail des deux façons : `docs/guide-admin.md`, section 6.3.

## Fichiers

| Fichier | Rôle |
| --- | --- |
| `tools/scripts/deploy-pi.sh` | sur le PC : compile `rcord-server`, `rcord-voice`, `rcord-cli` pour `aarch64-unknown-linux-gnu` (`cross`), construit l’interface (`npm ci`, `vite build`), retire les fins de ligne CRLF des fichiers texte, copie le tout dans `/tmp/rcord-deploy` sur le Pi et y lance `install-pi.sh` |
| `deploy/install-pi.sh` | sur le Pi, en root : utilisateur système `rcord`, binaires et scripts dans `/opt/rcord`, interface dans `/opt/rcord/ui`, fichier d’environnement `/etc/rcord/rcord.env` (créé au premier passage avec des secrets tirés de `/dev/urandom` pour la voix, les liens de fichiers, la double authentification et `/metrics`, droits `0600 root:root` ; secrets TOTP et `/metrics` ajoutés à un fichier existant qui ne les a pas), contrôle de `RCORD_TLS_MODE`, du nom HTTPS et des origines (`https://` seulement), certificat Tailscale et son minuteur en mode `tailscale`, unités systemd, réglages réseau, Caddyfile avec le nom et le mode TLS, pare-feu sur demande |
| `deploy/rcord.env.example` | variables de production : `RCORD_TLS_MODE`, écoute HTTP sur `127.0.0.1:8080` (seul Caddy y accède), base et fichiers dans `/var/lib/rcord`, `RCORD_ALLOWED_ORIGINS` sur la seule origine HTTPS, `RCORD_TRUSTED_PROXIES=127.0.0.1,::1`, `RCORD_PROXY_SECRET` (recopié dans le `Caddyfile`), `RCORD_UFW_INTERFACE`, secrets à remplir |
| `deploy/systemd/rcord-server.service`, `rcord-voice.service` | services durcis (`ProtectSystem=strict`, `NoNewPrivileges`, aucune capacité, filtre d’appels système `@system-service`, `UMask=0077`) ; le serveur écrit seulement dans `/var/lib/rcord` (`StateDirectory`, `0700`) ; redémarrage automatique ; le SFU redémarre seul sans couper le texte |
| `deploy/systemd/rcord-voice-account.conf`, `deploy/voice-env.sh` | relais vocal séparé du serveur : compte `rcord-voice`, réglages recopiés de `/etc/rcord/rcord.env` dans `/etc/rcord/rcord-voice.env` à chaque démarrage du relais, neuf variables au plus ; si `/etc/rcord/rcord.env` ne se lit pas ou si la copie ne peut pas s’écrire, le relais repart avec les réglages copiés à son démarrage précédent et le dit dans le journal ; posé sur une installation neuve, facultatif sur une installation existante (« Donner son propre compte au relais vocal ») |
| `deploy/systemd/rcord-backup.service`, `rcord-backup.timer` | sauvegarde quotidienne à 3 h 30 (± 15 min, rattrapée après une coupure) par `backup.sh`, 7 sauvegardes gardées |
| `deploy/systemd/rcord-tailscale-cert.service`, `rcord-tailscale-cert.timer` | J15, mode `tailscale` : chaque jour vers 4 h 10 (± 30 min, et 5 min après le démarrage), `tailscale cert --cert-file /etc/caddy/tls/rcord.crt --key-file /etc/caddy/tls/rcord.key --min-validity 720h <nom>` seulement si le certificat manque ou expire dans moins de 30 jours (`openssl x509 -checkend`), clé donnée au groupe `caddy`, Caddy rechargé |
| `tools/scripts/backup.sh` | `rcord-cli admin backup`, contrôle du dossier produit, rotation (`RCORD_BACKUP_KEEP`), copie facultative ailleurs (`RCORD_BACKUP_COPY_TO`) |
| `tools/scripts/restore.sh` | en root : arrête `rcord-server`, lance `rcord-cli admin restore <dossier> --yes` sous l’utilisateur `rcord`, redémarre le service (il reste arrêté si la restauration échoue) ; tous les salons publics sur le web de la sauvegarde sont fermés, l’accord donné à un service d’IA extérieur est à redonner, et les accès donnés à des sites par « Se connecter avec rcord » sont retirés |
| `deploy/caddy/Caddyfile` | TLS 1.3 seulement, certificat Let’s Encrypt automatique (`tls_acme`) ou fichiers de `tailscale cert` (`tls_tailscale`), redirection de `http://` vers `https://` (308), HSTS, HTTP/3, compression, en-têtes de sécurité, `/api/*`, `/gateway` et `/health` vers `127.0.0.1:8080`, `/metrics` fermé de l’extérieur (404), interface statique avec sa CSP (sans image `https:` tierce depuis J15) |
| `deploy/ufw-rules.sh` | refuse tout en entrée sauf SSH (limité en débit), 443 TCP et UDP, et le port média UDP, sur toutes les interfaces ou sur `RCORD_UFW_INTERFACE` seule (J15, par exemple `tailscale0`) ; `RCORD_ALLOW_HTTP=1` ouvre aussi le port 80 (défi ACME HTTP-01 et redirection), fermé par défaut : Caddy obtient alors son certificat par TLS-ALPN-01 sur le port 443 et rien n’est servi en clair |
| `deploy/docker/docker-compose.yml` | variante Docker : `server` et `voice` dans deux conteneurs sur le réseau privé `172.31.250.0/24` ; le relais ne garde que ses neuf variables et tourne sous un autre numéro de compte (`65532`) ; le canal de contrôle passe par `RCORD_VOICE_CONTROL_ADDR=voice:50001` (nom du service, résolu à chaque connexion) et `RCORD_VOICE_CONTROL_BIND=0.0.0.0:50001` (non publié) ; le port média UDP est publié tel quel ; l’API n’écoute que sur `127.0.0.1:8080` de l’hôte ; la passerelle du réseau (`172.31.250.1`) est déclarée proxy de confiance |

## Procédure

1. Sur le Pi : `sudo apt install caddy ufw`, accès SSH par clé, puis dans `/etc/ssh/sshd_config` `PasswordAuthentication no` et `PermitRootLogin no` ; `sudo apt install fail2ban` (jail `sshd` par défaut). Ces trois réglages ne sont pas automatisés.
2. Sur le PC : `./tools/scripts/deploy-pi.sh pi@<ip>`. Le premier passage crée `/etc/rcord/rcord.env` et s’arrête.
3. Sur le Pi, compléter `/etc/rcord/rcord.env` : `RCORD_TLS_MODE` (`tailscale` ou `acme`), `RCORD_PUBLIC_HOST` (nom `….ts.net` ou domaine), `RCORD_ALLOWED_ORIGINS=https://<nom>`, `RCORD_VOICE_PUBLIC_ADDR=<IP publique ou IP Tailscale>:50000` (adresse annoncée aux navigateurs par le SFU ; sans elle, c’est l’IP locale du Pi), et en mode `tailscale` `RCORD_UFW_INTERFACE=tailscale0`. En mode `tailscale`, installer d’abord `tailscale` et `openssl` et activer MagicDNS et HTTPS Certificates dans la console.
4. Sur le PC : `./tools/scripts/deploy-pi.sh pi@<ip> --firewall` (installe, applique le pare-feu, démarre `rcord-voice`, `rcord-server`, le minuteur de sauvegarde et recharge Caddy).
5. Premier administrateur, après s’être inscrit et avoir activé la double authentification : `sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin promote <nom> --yes'`, puis son identifiant dans `RCORD_ADMIN_ALLOWLIST` et `sudo systemctl restart rcord-server` (voir `SECURITY.md`). `RCORD_INITIAL_ADMIN` n’est plus lue depuis J34.

Sauvegarde à la main : `sudo systemctl start rcord-backup.service` ; les dossiers vont dans `/var/lib/rcord/backups/rcord-<horodatage>/`. Restauration : `sudo /opt/rcord/restore.sh /var/lib/rcord/backups/rcord-<horodatage> --yes` (le dossier doit être lisible par l’utilisateur `rcord`).

Mise à jour : relancer `deploy-pi.sh` ; au démarrage, `rcord-server` copie la base avant toute migration (`backups/pre-migration-…`). La migration `0012` (J6) supprime toutes les sessions existantes, qui étaient stockées en clair : chacun doit se reconnecter une fois.

Mise à jour R2 (migrations `0073` et `0074`) : faites d’abord une sauvegarde et vérifiez la place libre (trois fois la taille de `rcord.db` si `/var/lib/rcord` et `/var/tmp` sont sur le même disque). Au premier démarrage, le serveur efface pour de bon les notes de rappel posées sur des messages secrets et ne répond qu’ensuite. Les sauvegardes d’avant gardent ces notes : la marche à suivre, avec la liste des copies à supprimer après vérification, est dans `guide-admin.md`, section 13.

## Donner son propre compte au relais vocal

`rcord-voice` reçoit du trafic UDP de tout le monde. Il n’a besoin ni de la base, ni des fichiers, ni des secrets du serveur, sauf un : `RCORD_VOICE_TOKEN_SECRET`, qui signe leurs échanges.

- **Installation neuve** : rien à faire. `install-pi.sh` crée le compte `rcord-voice` et le relais ne lit que `/etc/rcord/rcord-voice.env`, refait à chaque démarrage du relais à partir de `/etc/rcord/rcord.env`. Vous continuez de modifier `rcord.env` seulement, puis `sudo systemctl restart rcord-voice`.
- **Installation existante** : rien ne change. `deploy-pi.sh` et `install-pi.sh` gardent le compte `rcord` pour le relais, comme avant, et le disent à chaque passage. **La séparation est facultative**, vous la faites si vous le voulez, quand vous le voulez.
- **Docker** : rien à faire. Au prochain `docker compose up -d`, le conteneur du relais ne garde que ses neuf variables ; il n’a jamais eu le volume des données. `.env` ne change pas.

### Marche à suivre facultative, sur une installation existante

Prévoyez une minute sans vocal : les appels en cours se coupent et reprennent.

1. Sur le PC : `./tools/scripts/deploy-pi.sh pi@<ip> --voice-account`. À la fin, le script écrit `the voice relay runs as rcord-voice and reads only its own settings`. Les mises à jour suivantes se font sans cette option : la séparation reste.
2. Sur le Pi, vérifiez le compte et l’état :

   ```bash
   systemctl show rcord-voice -p User -p ActiveState
   sudo cut -d= -f1 /etc/rcord/rcord-voice.env
   ```

   Attendu : `User=rcord-voice`, `ActiveState=active`, et une liste de neuf noms au plus, où `RCORD_VOICE_TOKEN_SECRET` est le seul secret.
3. Entrez à deux dans un salon vocal et parlez.

### Retour en arrière

Sur le Pi :

```bash
sudo mv /etc/systemd/system/rcord-voice.service.d/account.conf /root/rcord-voice-account.conf
sudo systemctl daemon-reload
sudo systemctl restart rcord-voice
```

Le relais reprend le compte `rcord` et `/etc/rcord/rcord.env`, et les mises à jour suivantes le laissent ainsi. Le compte `rcord-voice` et `/etc/rcord/rcord-voice.env` peuvent rester, plus rien ne s’en sert.

Le journal (`journalctl -u rcord-voice`), les certificats de Caddy, les sauvegardes et `/var/lib/rcord` (`StateDirectory`, `0700`, compte `rcord`) ne changent pas : le relais ne les lit pas.

Vérifié dans un dossier d’essai avec de fausses commandes système (`systemctl`, `useradd`) : installation neuve, installation d’avant mise à jour deux fois, séparation demandée, retour en arrière. Jamais lancé sur un vrai Pi ni avec un vrai systemd, Docker non plus.

## Variables propres au déploiement

- `RCORD_ALLOWED_ORIGINS` : origines admises par CORS et à l’ouverture des WebSocket, séparées par des virgules, `https://` seulement (une origine `http://` autre que `localhost` ou `127.0.0.1` empêche le démarrage depuis J15). Vide : seulement `localhost`, `127.0.0.1`, `[::1]` (tout port) et les origines Tauri ; une interface servie par Caddy sur le même nom que l’API passe aussi (même origine, et WebSocket dont l’origine égale l’hôte).
- `RCORD_TRUSTED_PROXIES` : proxys dont on lit `X-Forwarded-For` et `X-Forwarded-Proto`, en plus de la boucle locale (adresses ou plages CIDR). `127.0.0.1,::1` avec Caddy sur le Pi ; `172.31.250.1` avec Docker. Depuis J15, une requête en clair qui ne vient ni de la machine elle-même ni d’un de ces proxys avec `X-Forwarded-Proto: https` reçoit 403. Depuis la finalisation de J15, ces en-têtes ne sont lus qu’avec `X-Rcord-Proxy-Secret` égal à `RCORD_PROXY_SECRET`, que `install-pi.sh` tire au hasard et écrit dans le `Caddyfile` (`header_up`).
- `RCORD_VOICE_CONTROL_ADDR` (serveur) : `ip:port` ou `nom:port` du canal de contrôle du SFU, vide pour désactiver le SFU. `RCORD_VOICE_CONTROL_BIND` (SFU) : adresse d’écoute de ce canal, à garder sur la boucle locale ou un réseau privé (le canal est signé mais pas chiffré).
- `RCORD_VOICE_PUBLIC_ADDR` (SFU) : `ip:port` annoncé dans la réponse SDP.

## Non fait, non vérifié

Déploiement réel, certificats (Let’s Encrypt par Caddy comme `tailscale cert` et son minuteur), HTTP/3, redirection du port 80, pare-feu, durcissement systemd sur le noyau du Pi, minuteur de sauvegarde, restauration sur le Pi, compilation croisée (dont `aws-lc-sys` pour `aarch64`), image Docker, test de charge (`rcord-loadtest`), mesures de latence et de chiffrement du SFU sur le Pi.

Compilation seule depuis le PC : `./tools/scripts/cross-build.sh`.
