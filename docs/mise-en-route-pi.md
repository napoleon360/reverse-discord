# Mise en route sur le Raspberry Pi avec Tailscale

Cette fiche se suit seule, dans l’ordre, du poste Windows et du Pi. Elle installe rcord sur un Raspberry Pi 4 joignable seulement par votre tailnet, en HTTPS avec un certificat Tailscale. Le détail de chaque fichier est dans `docs/guide-admin.md` (sections 6 à 12) et `docs/deploy-raspberry-pi.md`.

> **Rien de ce qui suit n’a encore tourné sur un vrai Pi.** Caddy, systemd, Tailscale, ufw, `install-pi.sh`, `deploy-pi.sh` et la compilation croisée pour `aarch64` sont écrits et relus, mais jamais exécutés. La première installation est aussi un essai : à chaque étape, gardez la sortie d’une commande qui échoue.

Ce qu’il vous faut : un Pi 4 sous Raspberry Pi OS 64 bits (Bookworm) avec Tailscale installé, un compte administrateur de votre tailnet, et le poste Windows de développement avec ce dépôt.

## 1. Console Tailscale : MagicDNS et certificats HTTPS

1. Ouvrez la console d’administration de Tailscale, page **Machines**. Si le nom du Pi dit quelque chose de vous (prénom, adresse), renommez-le d’abord : l’étape suivante le publie.
2. Page **DNS** : activez **MagicDNS**.
3. Toujours page **DNS**, rubrique **HTTPS Certificates** : cliquez sur **Enable HTTPS** et acceptez l’avertissement. Les noms de vos machines seront inscrits dans le registre public de transparence des certificats.

Le nom HTTPS du Pi sera `pi.<votre-tailnet>.ts.net` (le préfixe est le nom de la machine).

## 2. Sur le Pi : paquets, nom et adresse

```bash
sudo apt update
sudo apt install caddy ufw openssl fail2ban
sudo tailscale up
tailscale ip -4
```

Notez l’adresse `100.x.y.z` affichée, et le nom complet du Pi (page **Machines** de la console, ou `tailscale status` sur le Pi).

## 3. SSH par clé seulement

Depuis le poste Windows (Git Bash) : `ssh-copy-id pi@<IP Tailscale>`, puis vérifiez qu’une connexion `ssh pi@<IP Tailscale>` ne demande plus de mot de passe. Sur le Pi :

```bash
printf 'PasswordAuthentication no\nPermitRootLogin no\n' | sudo tee /etc/ssh/sshd_config.d/10-rcord.conf
sudo systemctl reload ssh
```

Ouvrez une **nouvelle** session SSH pour vérifier avant de fermer l’ancienne.

## 4. Sur le poste Windows : outils de compilation

- Git Bash (les scripts de déploiement sont en bash), `ssh` et `scp` dans le `PATH` ;
- Rust (rustup), puis `cargo install cross --locked` ;
- Docker Desktop **démarré** : `cross` compile dans un conteneur ;
- Node.js 20 ou plus récent, pour construire l’interface.

## 5. Premier déploiement : création du fichier de configuration

Dans Git Bash, à la racine du dépôt :

```bash
./tools/scripts/deploy-pi.sh pi@<IP Tailscale>
```

C’est **le premier point qui peut échouer** : la compilation croisée pour `aarch64` (dont `aws-lc-sys`) n’a jamais été tentée. Gardez la sortie complète si elle échoue.

Ce premier passage crée `/etc/rcord/rcord.env` (droits `0600 root:root`) avec cinq secrets tirés au hasard (`RCORD_VOICE_TOKEN_SECRET`, `RCORD_ATTACHMENT_URL_SECRET`, `RCORD_TOTP_SECRET`, `RCORD_METRICS_TOKEN`, `RCORD_PROXY_SECRET`), puis s’arrête.

## 6. Remplir `/etc/rcord/rcord.env`

Sur le Pi, `sudo nano /etc/rcord/rcord.env`, et posez :

```
RCORD_TLS_MODE=tailscale
RCORD_PUBLIC_HOST=pi.<votre-tailnet>.ts.net
RCORD_ALLOWED_ORIGINS=https://pi.<votre-tailnet>.ts.net
RCORD_VOICE_PUBLIC_ADDR=<IP Tailscale>:50000
RCORD_UFW_INTERFACE=tailscale0
```

Vérifiez aussi, sans les modifier :

- `RCORD_TRUSTED_PROXIES=127.0.0.1,::1` (Caddy est sur le Pi) ;
- `RCORD_TOTP_SECRET`, `RCORD_METRICS_TOKEN` et `RCORD_PROXY_SECRET` ne sont pas vides. `RCORD_PROXY_SECRET` doit rester 64 caractères hexadécimaux : `install-pi.sh` le recopie dans le `Caddyfile`, qui l’envoie au serveur (`X-Rcord-Proxy-Secret`). Sans lui, le serveur ignore l’adresse réelle des clients (tous partageraient une seule limite de débit).
- Gardez une copie de `RCORD_TOTP_SECRET` hors du Pi (gestionnaire de mots de passe) : sans elle, une base restaurée qui contient des secrets de double authentification refuse de démarrer.
- `RCORD_OAUTH_ENC_KEY` n’est pas vide (tirée au hasard par `install-pi.sh` depuis J46b, ajoutée aussi à un fichier existant au déploiement suivant). Elle chiffre en AES-256-GCM les jetons des connexions OAuth (et la clé DPoP de Bluesky) et signe les flux de connexion : gardez-en une copie hors du Pi. La changer rend les jetons enregistrés illisibles (les connexions restent affichées, mais « Actualiser » demande de les relier de nouveau).

### Connexions vérifiées (facultatif, J46b, J49, J57)

Les connexions de profil (GitHub, Spotify, Twitch, Steam, Riot Games, YouTube, Bluesky, Reddit, Epic Games, Battle.net, Roblox, X, TikTok, AniList, domaine) sont vérifiées par le service lui-même. La vérification de domaine marche sans rien ajouter : le serveur interroge le résolveur DNS de `/etc/resolv.conf` (ou `RCORD_DNS_RESOLVER=<ip>[:port]`). Pour les autres, ajoutez seulement les lignes des fournisseurs voulus :

```
RCORD_PUBLIC_URL=https://pi.<votre-tailnet>.ts.net
RCORD_OAUTH_GITHUB_CLIENT_ID=...
RCORD_OAUTH_GITHUB_CLIENT_SECRET=...
RCORD_OAUTH_SPOTIFY_CLIENT_ID=...
RCORD_OAUTH_TWITCH_CLIENT_ID=...
RCORD_OAUTH_TWITCH_CLIENT_SECRET=...
RCORD_OAUTH_STEAM_CLIENT_SECRET=<clé Web API Steam>
RCORD_OAUTH_RIOT_CLIENT_ID=...
RCORD_OAUTH_RIOT_CLIENT_SECRET=...
RCORD_OAUTH_RIOT_REGION=europe
RCORD_OAUTH_YOUTUBE_CLIENT_ID=...
RCORD_OAUTH_YOUTUBE_CLIENT_SECRET=...
RCORD_OAUTH_REDDIT_CLIENT_ID=...
RCORD_OAUTH_REDDIT_CLIENT_SECRET=...
RCORD_OAUTH_REDDIT_USERNAME=<votre nom Reddit>
RCORD_OAUTH_EPIC_CLIENT_ID=...
RCORD_OAUTH_EPIC_CLIENT_SECRET=...
RCORD_OAUTH_BATTLENET_CLIENT_ID=...
RCORD_OAUTH_BATTLENET_CLIENT_SECRET=...
RCORD_OAUTH_BATTLENET_REGION=eu
RCORD_OAUTH_ROBLOX_CLIENT_ID=...
RCORD_OAUTH_ROBLOX_CLIENT_SECRET=...
RCORD_OAUTH_X_CLIENT_ID=...
RCORD_OAUTH_X_CLIENT_SECRET=...
RCORD_OAUTH_TIKTOK_CLIENT_KEY=...
RCORD_OAUTH_TIKTOK_CLIENT_SECRET=...
RCORD_OAUTH_ANILIST_CLIENT_ID=...
RCORD_OAUTH_ANILIST_CLIENT_SECRET=...
RCORD_OAUTH_BLUESKY_ENABLED=false
```

- Les fournisseurs de J57 ont chacun leurs conditions (revue de l’application chez TikTok, Epic, Roblox et Google pour YouTube, YouTube Data API v3 à activer, offre d’API de X, accès à l’API Reddit approuvé) : section 16.2 de `docs/guide-admin.md`. Instagram et Crunchyroll ne sont pas proposés (section 16.3).
- **Bluesky** : `RCORD_OAUTH_BLUESKY_ENABLED=true` ne suffit pas sur un Pi joignable seulement par le tailnet. Le serveur d’autorisation de Bluesky télécharge lui-même `https://<hôte>/api/connections/bluesky/client-metadata.json` : l’instance doit être joignable depuis Internet en https sur le port 443. Sinon, laissez `false`.

- `RCORD_PUBLIC_URL` est l’origine https exacte de l’instance (sans chemin ni barre finale) : c’est d’elle que le serveur tire l’adresse de retour, jamais du client.
- Chez chaque fournisseur, déclarez une application dont l’adresse de retour est `https://<hôte>/api/v1/connections/<fournisseur>/callback` (`github`, `spotify`, `twitch`, `riot`, `youtube`, `reddit`, `epic`, `battlenet`, `roblox`, `x`, `tiktok`, `anilist` ; Bluesky n’a pas d’application à déclarer) : GitHub → Settings → Developer settings → OAuth Apps ; Spotify → developer.spotify.com/dashboard (Web API) ; Twitch → dev.twitch.tv/console/apps ; Riot Games → developer.riotgames.com, produit approuvé avec accès RSO (une clé de développement ne suffit pas, démarche en section 16.1 de `docs/guide-admin.md`). Riot Games reste désactivé tant que ses deux identifiants manquent ; `RCORD_OAUTH_RIOT_REGION` choisit la grappe de l’API Account (`europe`, `americas` ou `asia`). Steam n’a pas d’application : demandez une clé Web API sur steamcommunity.com/dev/apikey (domaine de l’instance).
- Un fournisseur sans identifiants n’apparaît pas dans Paramètres → Connexions ; le journal de démarrage liste `available=` et `unavailable=`.
- Une instance joignable seulement par le tailnet convient, sauf pour Bluesky : le navigateur de l’utilisateur revient sur l’instance, le fournisseur ne la contacte jamais. Le Pi, lui, doit joindre les API des fournisseurs (sortie https).

## 7. Second déploiement avec le pare-feu, puis contrôles

Sur le poste Windows :

```bash
./tools/scripts/deploy-pi.sh pi@<IP Tailscale> --firewall
```

Puis sur le Pi :

```bash
systemctl status rcord-tailscale-cert caddy rcord-server rcord-voice
sudo openssl x509 -enddate -noout -in /etc/caddy/tls/rcord.crt
systemctl list-timers rcord-tailscale-cert.timer
sudo ufw status verbose
sudo stat -c '%a %U:%G' /etc/caddy/Caddyfile
sudo grep -c 'header_up x-rcord-proxy-secret' /etc/caddy/Caddyfile
```

Attendu :

- les quatre unités sont actives (le service de certificat est `oneshot` : « inactive (dead) » après un succès est normal, vérifiez `Result=success`) ;
- le certificat finit dans environ 90 jours ;
- le minuteur a une prochaine échéance ;
- ufw n’ouvre 443 et `50000/udp` que sur `tailscale0`, plus SSH ;
- le `Caddyfile` est en `640 root:caddy` ;
- la commande `grep -c` affiche `1`.

## 8. Premier administrateur

Depuis J34, seul l’hôte nomme un administrateur : le premier compte inscrit n’a aucun droit particulier.

1. Ouvrez `https://pi.<votre-tailnet>.ts.net` depuis une machine du tailnet et inscrivez-vous.
2. Activez la double authentification dans Paramètres → Mon compte. Elle est obligatoire : sans elle, le Panneau Admin reste fermé même après la promotion (403 `40057`).
3. Sur le Pi, promouvez le compte :

   ```bash
   sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin promote <votre nom> --yes'
   ```

   La commande ouvre directement la base (le serveur peut tourner) et affiche `<identifiant> admin`. Sans `--yes`, elle demande de retaper le nom dans un terminal interactif.
4. Recopiez l’identifiant numérique affiché dans `RCORD_ADMIN_ALLOWLIST` (`sudo nano /etc/rcord/rcord.env`, par exemple `RCORD_ADMIN_ALLOWLIST=123456789012345678`, plusieurs identifiants séparés par des virgules), puis redémarrez le serveur :

   ```bash
   sudo systemctl restart rcord-server
   ```

   Une fois la liste posée, un compte marqué administrateur en base mais absent de la liste reçoit 403 `40059` sur `/admin/…`.

Rechargez la page : le bouton « Administration » apparaît dans le panneau du compte. Les actions destructrices du Panneau Admin redemandent le mot de passe ou un code de double authentification (mode sudo, valable 10 minutes). Dans « Administration », passez les inscriptions en mode « sur invitation » si l’instance ne doit pas être ouverte à tout le tailnet.

## 9. Réinstaller l’application de bureau sur chaque PC

Désinstallez l’application de J14 (Paramètres Windows, Applications), puis installez `dist\windows\rcord_1.0.0_x64-setup.exe` reconstruit en J15. L’ancienne accepte encore une adresse `http://` et charge des images de sites tiers. À la première connexion, saisissez `https://pi.<votre-tailnet>.ts.net`.

## 10. Essai réel

Dans un navigateur du tailnet, puis dans l’application de bureau : connexion, un message, un fichier, un salon vocal à deux (le SFU annonce l’IP Tailscale du Pi), et un partage d’écran. Si la voix ne s’établit pas, notez ce qu’affiche le dock vocal et la sortie de `journalctl -u rcord-voice -n 50` sur le Pi.

## 11. Ce qui ne doit pas répondre

Depuis le poste Windows :

```bash
curl -m 5 http://<IP Tailscale>:8080/health
curl -m 5 -o /dev/null -w '%{http_code}\n' http://pi.<votre-tailnet>.ts.net/
```

Attendu :

- la première commande échoue (connexion refusée ou délai dépassé : le serveur n’écoute que sur `127.0.0.1` du Pi) ;
- la seconde affiche `308` (redirection vers HTTPS) si le port 80 est ouvert. Il reste fermé par défaut (choix validé), donc un délai dépassé est aussi correct.

Sur le Pi :

```bash
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8080/metrics
sudo bash -c '. /etc/rcord/rcord.env; curl -s -H "Authorization: Bearer $RCORD_METRICS_TOKEN" http://127.0.0.1:8080/metrics | head -3'
```

La première doit afficher `401`, la seconde des lignes `# HELP`.

## 12. Renouvellement du certificat : à votre charge

Le certificat Tailscale dure 90 jours. Le minuteur `rcord-tailscale-cert.timer` tente chaque nuit (entre 4 h 10 et 4 h 40) de le renouveler quand il lui reste moins de 30 jours, puis recharge Caddy. Notez la date de fin (étape 7) dans un agenda, un mois avant. Ce jour-là, sur le Pi :

```bash
journalctl -u rcord-tailscale-cert -n 20
sudo openssl x509 -enddate -noout -in /etc/caddy/tls/rcord.crt
```

Si le certificat n’a pas été renouvelé, lancez `sudo systemctl start rcord-tailscale-cert.service` et relisez le journal.

## 13. Plus tard

- **Mise à jour R2 sur un Pi déjà en service** : `sudo systemctl start rcord-backup.service` d’abord, puis `df -h /var/lib/rcord /var/tmp` (trois fois la taille de `rcord.db` libre sur un seul disque), puis `deploy-pi.sh`. Le premier démarrage efface pour de bon les notes de rappel posées sur des messages secrets ; `sudo journalctl -u rcord-server | grep "secret messages"` dit quand c’est fini. Après un ou deux jours sans souci, supprimez les sauvegardes d’avant, qui gardent ces notes : liste et commandes dans `guide-admin.md`, section 13. Une installation neuve n’est pas concernée.
- **Domaine public (ACME)** : `RCORD_TLS_MODE=acme`, `RCORD_PUBLIC_HOST` et `RCORD_ALLOWED_ORIGINS` sur le domaine, `RCORD_VOICE_PUBLIC_ADDR` sur l’IP publique, `RCORD_UFW_INTERFACE=` vide. Sur la box, redirigez 443 (TCP et UDP) et `50000/udp` vers le Pi, plus 80 en TCP si vous voulez la redirection vers HTTPS (sur le Pi, `sudo ufw allow 80/tcp`). Puis `deploy-pi.sh pi@<ip> --firewall` (section 6.3 du guide d’administration).
- **sqlx 0.9.1** : l’avis RUSTSEC-2026-0459 (SQLite embarqué) reste ignoré dans `deny.toml`. Le corriger demande sqlx 0.9.1, donc de passer `rust-version` de 1.91 (depuis J62a) à 1.94 : environ une demi-journée (section 9 de `ETAT_PROJET.md`).
- **Avis « non maintenu » de Tauri** : `proc-macro-error`, `zvariant`, `zbus_names` et `zvariant_derive`, tirés sous Linux par Tauri et ses greffons, sont des exceptions nommées dans `deny.toml`, à revoir le 18 février 2027 (ou dès que Tauri quitte gtk-rs 0.18 et zbus 5). Ils ne concernent pas le Pi. À la revue, `cargo deny --exclude rcord-desktop check advisories` et `cargo deny --target x86_64-pc-windows-msvc check advisories` doivent passer sans ces exceptions.
