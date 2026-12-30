# Nex pour rcord

Nex est le robot communautaire francophone des serveurs rcord : modération avec casier, journal du staff, menus contextuels et cartes PNG. Il est écrit en Python avec le SDK `rcord_bot` de ce dépôt et la bibliothèque standard, sans autre dépendance.

Nex couvre, depuis J51c-3 : modération, sécurité (AutoMod, anti-raid, anti-nuke, captcha), accueil et panneaux de rôles, niveaux, économie, boutique, bourse et casino, musique et radio, tickets, giveaways, événements, suggestions, anniversaires, vocaux temporaires, jeux et sondages, commandes personnalisées, salons de statistiques, thèmes de serveur, utilitaires, commandes d’hébergement et sonde de santé. Nex ne répond qu’aux commandes slash et aux composants (boutons, menus, fenêtres) : il n’a pas de préfixe.

Depuis J51d-1, **Nex est le bot officiel de chaque instance rcord** : `rcord-server` crée son application, l’ajoute aux serveurs avec un rôle minimal et le lance lui-même (section suivante). Les sections 1 à 4 décrivent le lancement à la main, pour une instance plus ancienne ou pour un robot à part.

## Prérequis

- Python 3.11 ou plus récent : le SDK `rcord_bot` 0.3 l’exige. Raspberry Pi OS Bookworm fournit Python 3.11.
- Le SDK du dépôt (`sdk/python`), installé dans l’environnement de Nex.
- Les dépendances de `pyproject.toml`, obligatoires depuis J51e : `yt-dlp` (musique en ligne), `Pillow` (cartes de rang et d’accueil, graphiques, captcha) et `tzdata` (fuseaux horaires IANA). `run-nex.ps1` (donc `tools/scripts/run-local.ps1`) et, sur le Pi, `install-pi.sh` les installent et les réinstallent dès que `pyproject.toml` change, et gardent les versions en place quand le réseau manque ; `python -m nex_rcord doctor` dit ce qui est installé ; à la main : `python -m pip install yt-dlp "Pillow>=12,<14" tzdata`. Il n’y a plus de moteur d’images en Python pur ni de variable `NEX_PNG_BACKEND`.
- ffmpeg, nécessaire à la musique en ligne (`/music play` par nom ou par lien YouTube, SoundCloud, Bandcamp), au volume, aux filtres et aux fichiers MP3, FLAC, WAV ou M4A : `sudo apt install ffmpeg`, ou `NEX_FFMPEG` vers son chemin. Sans lui, la radio joue encore les stations intégrées, les fichiers Ogg Opus et les flux HTTPS en Ogg Opus.
- Polices, facultatif : Nex embarque DejaVu Sans (latin, grec, cyrillique) et complète avec les polices du système. Sur un Pi, `sudo apt install fonts-noto-cjk fonts-noto-color-emoji` donne le chinois, le japonais, le coréen et les emojis sur les cartes ; sans elles, un caractère inconnu devient un cadre.
- Une instance rcord J50b ou plus récente.

## Nex, bot officiel de l’instance (rcord J51d-1 et plus récent)

Rien à créer ni à copier : au premier démarrage, `rcord-server` crée l’application « Nex », son compte robot et ses intents, puis écrit le jeton dans `<RCORD_DATA_DIR>/official-bot/token` (fichier `0600` sous Unix). Le jeton n’est stocké que haché dans la base, et n’apparaît ni dans un argument ni dans un journal.

- **Lancement** : `rcord-server` lance Nex dès que son écoute est ouverte, lui passe l’adresse et le jeton par l’environnement (`RCORD_URL`, `RCORD_BOT_TOKEN`), le relance après un arrêt inattendu (1 s, puis le double, 5 min au plus) et l’arrête avec lui, même s’il est tué d’office. Python 3.11 ou plus : `NEX_PYTHON`, sinon `.venv` de ce dossier, sinon `python3` ou `python`. Sans Python ou sans ce dossier, le serveur démarre quand même et l’écrit dans son journal. `RCORD_OFFICIAL_BOT_AUTOSTART=0` coupe ce lancement ; `RCORD_OFFICIAL_BOT_PROVISION=0` empêche la création de l’application.
- **En local** : `tools/scripts/run-local.ps1` prépare `.venv` (`run-nex.ps1 -Prepare`) puis lance `rcord-server`, qui lance Nex ; ses données vont dans `data/nex` et son journal dans `data/nex-logs` (sauf `NEX_DATA_DIR` ou `NEX_LOG_DIR` déjà définis). `-NoNex` lance l’instance sans lui.
- **Serveurs** : chaque serveur existant et chaque nouveau serveur reçoit Nex avec le rôle « Nex » : voir les salons, écrire, joindre des fichiers, réagir, jamais administrateur. Le propriétaire peut relever ce rôle, un redémarrage ne le rabaisse pas. Un serveur qui expulse, bannit ou désinstalle Nex ne le revoit plus de lui-même ; un administrateur peut le réinstaller par son lien.
- **Badge** : le compte de Nex porte le badge **OFFICIEL**, dans les messages, la liste des membres et le profil.
- **Messages privés** : chacun peut écrire à Nex et y lancer ses commandes marquées MP (`/help`, `/ping`, `/info bot`, `/fun`, `/langue`, l’absence, les statistiques, l’IA et les outils ci-dessous). Nex y répond avec des fiches, des boutons et des fichiers ; un autre robot reste limité au texte.
- **Administration** : `rcord-cli admin official-bot show`, `set <application_id>`, `clear`, `rotate-token` (serveur arrêté possible). Après `rotate-token`, relancez `rcord-server` (ou `nex-rcord.service`).
- **Vous faisiez déjà tourner Nex à la main** : avant la mise à jour, ajoutez `RCORD_OFFICIAL_BOT_PROVISION=0` à l’environnement de `rcord-server`, pour qu’aucun second Nex ne soit créé. Après la mise à jour, désignez votre application existante (`rcord-cli admin official-bot set <application_id>`), puis `rotate-token` pour écrire son jeton dans le dossier de données. Retirez la variable, videz `NEX_TOKEN` dans `.env` (ou `/etc/nex-rcord/nex.env`), arrêtez l’ancien lancement et relancez `rcord-server` : un même jeton ne tourne qu’une fois (code 3). Commandes complètes : `docs/guide-admin.md`, section 19.

## 1. Créer l’application et son robot

1. Dans rcord, ouvrez **Paramètres utilisateur › Portail Développeur**, onglet **Applications et robots**.
2. Saisissez un nom (« Nex ») dans **Nom de la nouvelle application** et validez.
3. Onglet **Robot** : copiez le jeton. Il n’est affiché qu’une fois ; s’il fuit, utilisez **Réinitialiser le jeton**.
4. Toujours dans **Robot**, section **Intents du gateway**, cochez :
   - **Serveurs** ;
   - **Membres** : arrivées, départs et rôles, nécessaires à la hiérarchie, à l’anti-raid, au captcha, à l’accueil et aux autoroles ;
   - **Messages** ;
   - **Contenu des messages** : Nex l’utilise pour joindre un extrait du message signalé avec **Signaler au staff**. Sans lui, le signalement arrive sans extrait, et Nex l’écrit dans son journal au démarrage ;
   - **États vocaux** : XP vocale et musique (qui est dans le salon, vote, départ automatique). Sans lui, aucune minute en vocal n’est comptée, la musique ne voit pas ses auditeurs, et `/config diagnostic` le signale.

   Pourquoi garder **Contenu des messages** alors que toutes les commandes de Nex sont des commandes slash : rcord masque le texte des messages lus par un robot qui n’a pas cet intent, et le signalement au staff lit le message visé. L’AutoMod et la saisie du code du captcha lisent aussi les messages par la chaîne `on_message`, qui n’a pas d’étape de commande ; l’XP des messages y passe aussi, après les filtres : un message bloqué ne rapporte rien. Les déclencheurs des commandes personnalisées y passent aussi : sans **Contenu des messages**, ils restent muets, tandis que `/perso` marche toujours, et la rubrique **Commandes perso** de `/config voir` le dit. Le transcript d’un ticket relit le salon du ticket : sans **Contenu des messages**, il ne contient que les auteurs et les heures, et `/ticket setup` le signale. **Messages** reste nécessaire pour recevoir ces messages, **Membres** pour la hiérarchie et les rôles. Un message voilé d’un salon Spoiler (`spoiler: true`) ne s’affiche jamais en clair dans le journal ni dans un transcript : dans le journal, l’extrait d’une alerte AutoMod ou d’un signalement au staff devient « Masqué : message d’un salon Spoiler », de même que la détection d’un mot, d’un lien ou d’une invitation, et le transcript d’un ticket replie chaque message voilé, avec ses embeds et ses fichiers, sous « Spoiler : afficher le message », et chaque fichier marqué spoiler d’un message ordinaire (un transfert depuis un salon Spoiler, par exemple) sous « Spoiler : afficher le fichier ». « Infos / Traduire message » n’envoie jamais un message voilé au service de traduction (la carte le signale), le résumé IA de `/recap` reçoit « [Spoiler] » à la place de son texte, et « Fond de carte XP » refuse une image marquée spoiler.

## 2. Inviter Nex sur un serveur

1. Onglet **Installation** du Portail Développeur : cochez ces permissions.

   | Permission | Utilisée par |
   |---|---|
   | Voir les salons | tout |
   | Envoyer des messages | tout |
   | Joindre des fichiers | cartes PNG, captcha, cartes de bienvenue, cartes de rang, transcripts des tickets |
   | Gérer les messages | `clear`, AutoMod |
   | Gérer les salons | `slowmode`, création et suppression des salons de tickets et des vocaux temporaires, salons de statistiques, thèmes |
   | Gérer les permissions | `lock`, `unlock`, anti-raid, préparation du salon de vérification, salons privés des tickets, contrôles des vocaux temporaires, salons de statistiques (connexion refusée) |
   | Déplacer des membres | vocaux temporaires |
   | Se connecter, Parler | musique et radio, vocaux temporaires |
   | Gérer le serveur | autoroles, captcha, règlement, panneaux de rôles, rôle de masse, quarantaine, anti-nuke, récompenses de niveau, rôle d’anniversaire, rôles des thèmes, rôle des commandes personnalisées |
   | Voir le journal d’audit | anti-nuke |
   | Expulser des membres | `kick`, captcha échoué, comptes trop jeunes |
   | Bannir des membres | `ban`, `unban`, `softban` |
   | Exclure temporairement | `timeout`, `untimeout`, paliers, AutoMod |

   Sur rcord, attribuer ou retirer un rôle à un membre exige **Gérer le serveur**, et non **Gérer les permissions**, qui ne sert qu’aux permissions des salons. Sans elle, les autoroles, le captcha, le règlement et les panneaux de rôles échouent : `/config diagnostic` le signale. Le robot doit aussi détenir **toutes les permissions du rôle** qu’il attribue ou retire, et être placé au-dessus. Nex refuse donc, dès le réglage, un rôle qui porte une permission qu’il n’a pas. L’anti-nuke ne peut retirer un rôle administrateur que si Nex est lui-même administrateur.

2. Ouvrez le **Lien d’installation** et choisissez le serveur.
3. Dans les paramètres du serveur, placez le rôle de Nex **au-dessus** des rôles des membres qu’il doit sanctionner. Nex refuse toujours de sanctionner un supérieur de l’auteur, le propriétaire, ou un membre placé au-dessus de lui.
4. Sur le serveur, lancez `/config logs` pour choisir le salon du journal, puis `/config diagnostic` : Nex y vérifie ses intents et ses permissions, module par module.

## 3. Lancer Nex sur un PC

Depuis la racine du dépôt :

```powershell
cd bots/nex-rcord
python -m venv .venv
.venv\Scripts\activate
python -m pip install ../../sdk/python
copy .env.example .env
```

Sous Linux ou macOS, activez l’environnement avec `source .venv/bin/activate` et copiez avec `cp .env.example .env`.

Ouvrez `.env`, renseignez `NEX_TOKEN` et `NEX_INSTANCE_URL`, puis lancez :

```
python -m nex_rcord
```

Nex lit le fichier `.env` du dossier où vous le lancez. Une variable d’environnement déjà définie l’emporte sur le fichier. Ctrl+C l’arrête proprement : il termine les réponses en cours, enregistre et ferme sa base.

### Démarrage rapide sous Windows (`run-nex.ps1`)

Contre une instance rcord lancée sur le même PC (`http://127.0.0.1:8080`), le script fait tout le reste :

```powershell
cd bots/nex-rcord
$env:RCORD_BOT_TOKEN = "le jeton du robot"
./run-nex.ps1
```

Il marche avec Windows PowerShell 5.1 comme avec PowerShell 7. Il vérifie que Python 3.11 ou plus récent est installé, crée `.venv` au premier lancement, y installe le SDK du dépôt et les dépendances de `pyproject.toml`, affiche l’état des outils (« Outils de Nex : », ce que donne `python -m nex_rcord doctor`), puis lance Nex. Si l’installation des dépendances échoue alors qu’elles sont déjà là (machine hors ligne), il garde les versions en place, l’écrit en jaune et réessaie au lancement suivant ; s’il en manque une, il s’arrête. Le jeton vient de `RCORD_BOT_TOKEN` (ou `NEX_TOKEN`), sinon du fichier `.env` du dossier. `-Url` vise une autre instance, `-Check` prépare tout et vérifie le jeton et l’adresse sans lancer Nex, `-Reinstall` recrée `.venv` et réinstalle le SDK, et `-Help` décrit chaque option. Si PowerShell refuse les scripts, lancez `powershell -ExecutionPolicy Bypass -File run-nex.ps1`.

### Variables d’environnement

| Variable | Par défaut | Rôle |
|---|---|---|
| `NEX_TOKEN` (ou `RCORD_BOT_TOKEN`) | obligatoire | jeton du robot |
| `NEX_INSTANCE_URL` (ou `RCORD_URL`) | obligatoire | adresse de l’instance, sans `/api` ; `http://` seulement vers cette machine, sauf `NEX_ALLOW_INSECURE` |
| `NEX_ALLOW_INSECURE` | vide | `oui` autorise `http://` vers une autre machine ; réservé à un réseau de test |
| `NEX_OWNER_IDS` | vide | identifiants des personnes qui hébergent Nex, séparés par des virgules ; vide : `/owner` refusé à tous |
| `NEX_DATA_DIR` | `data` | base SQLite, sauvegardes, verrou d’instance |
| `NEX_LOG_DIR` | `logs` | journal tournant `nex.log` |
| `NEX_LOG_LEVEL` | `INFO` | `DEBUG`, `INFO`, `WARNING` ou `ERROR` |
| `NEX_BACKUP_HOURS` | `24` | heures entre deux sauvegardes à chaud, de 1 à 168 |
| `NEX_XP_IMAGE_HOSTS` | liste intégrée | domaines autorisés pour les fonds de carte de rang ; `aucun` les interdit tous |
| `NEX_DEEPL_KEY` | vide | clé DeepL |
| `NEX_DEEPL_URL` | API de DeepL | autre point d’accès DeepL compatible |
| `NEX_LIBRETRANSLATE_URL`, `NEX_LIBRETRANSLATE_KEY` | vide | serveur LibreTranslate et sa clé |
| `NEX_FFMPEG` | `ffmpeg` du PATH | programme ffmpeg, chemin complet, ou `aucun` |
| `NEX_MUSIC_DIR` | `data/musique` | dossier des fichiers que `/music play` peut lire |
| `NEX_YTDLP` | activé si `yt-dlp` est installé | `aucun` coupe la musique en ligne ; `oui` l’exige et refuse de démarrer sans le module |
| `NEX_YTDLP_JS` | premier trouvé parmi `deno`, `node`, `bun`, `quickjs` | moteur JavaScript que `yt-dlp` peut lancer pour YouTube, ou son chemin ; `aucun` l’interdit (réglage de l’unité systemd) |
| `NEX_MUSIC_MAX_MINUTES` | `180` | durée maximale d’un titre en ligne, de 1 à 720 minutes |
| `NEX_AI_EXTERNAL_URL`, `NEX_AI_EXTERNAL_MODEL` | vide | fournisseur d’IA externe pour `/ask` et son modèle ; `https://` seulement (section « IA externe pour `/ask` ») |
| `NEX_AI_EXTERNAL_KEY` ou `NEX_AI_EXTERNAL_KEY_FILE` | vide | clé de ce fournisseur, ou fichier qui la contient ; jamais journalisée ni affichée |
| `HEALTHCHECK_PORT` | vide | active la sonde `GET /health` sur ce port |
| `HEALTHCHECK_HOST` | `127.0.0.1` | adresse d’écoute de la sonde ; `0.0.0.0` seulement derrière un pare-feu |

## 4. Lancer Nex sur un Raspberry Pi (systemd)

### Installation automatique (J51e-2)

Depuis le PC, `tools/scripts/deploy-pi.sh pi@<ip>` (guide d’administration, section 6.2) emporte Nex avec rcord : `install-pi.sh` l’installe et le met à jour sans autre geste. À chaque passage, il :

1. vérifie que le Pi a Python 3.11 ou plus récent avec son module `venv` (`sudo apt install python3-venv` s’il manque), crée l’utilisateur système `nex`, `/opt/nex-rcord` et `/etc/nex-rcord` (`0700 root`) ;
2. crée `/opt/nex-rcord/venv` s’il n’existe pas ou n’est plus utilisable ;
3. installe les dépendances lues dans `pyproject.toml` (`yt-dlp`, `Pillow`, `tzdata`) quand ce fichier a changé depuis le dernier passage (empreinte gardée dans `venv/nex-deps.sha256`) ou qu’un module manque. Si le Pi est hors ligne et que les trois modules sont déjà là, il garde les versions en place, l’écrit, et réessaie au passage suivant ; s’il en manque un, Nex n’est pas installé, mais rcord l’est quand même ;
4. remplace `/opt/nex-rcord/nex_rcord` et `/opt/nex-rcord/rcord_bot` : le SDK du dépôt est copié à côté du code, jamais installé par `pip`, donc toujours à la version de Nex ;
5. crée `/etc/nex-rcord/nex.env` (`0600 root`) seulement s’il n’existe pas, avec `NEX_INSTANCE_URL=http://127.0.0.1:<port de RCORD_HTTP_BIND>` ; un fichier existant n’est jamais modifié ;
6. installe et active `nex-rcord.service`, prévient si ffmpeg manque, puis affiche l’état des outils tel que l’unité le verra.

Ce qui reste à faire à la main, une fois : `sudo apt install ffmpeg` (musique en ligne, volume, filtres) et, pour les cartes, `sudo apt install fonts-noto-cjk fonts-noto-color-emoji`. Un `sudo systemctl mask nex-rcord` fait avant le déploiement saute toute l’étape : Nex n’est ni installé ni touché. Une installation faite à la main avant J51e-2 est reprise telle quelle : son `venv` et son `nex.env` sont gardés. Cette installation automatique n’a jamais été essayée sur un Pi (répétition sur un dossier de test seulement).

Pour revoir l’état des outils, sur le Pi :

```sh
cd /opt/nex-rcord && sudo -u nex env NEX_YTDLP_JS=aucun venv/bin/python -m nex_rcord doctor
```

`doctor` affiche la version de `yt-dlp`, de `Pillow`, de `tzdata` et de ffmpeg, et l’état du moteur JavaScript, sans se connecter à rcord ; il sort avec le code 1 si l’un des trois paquets manque. `/config diagnostic` montre la même chose dans rcord, champ « Chaîne média et outils ».

### Installation à la main

Sans `deploy-pi.sh`, depuis la racine du dépôt, sur le Pi :

```sh
sudo useradd --system --home-dir /opt/nex-rcord --shell /usr/sbin/nologin nex
sudo mkdir -p /opt/nex-rcord /etc/nex-rcord
sudo cp -r bots/nex-rcord/nex_rcord sdk/python/rcord_bot /opt/nex-rcord/
sudo python3 -m venv /opt/nex-rcord/venv
sudo /opt/nex-rcord/venv/bin/python -m pip install yt-dlp "Pillow>=12,<14" tzdata
sudo apt install ffmpeg
sudo install -m 600 -o root -g root bots/nex-rcord/.env.example /etc/nex-rcord/nex.env
sudo nano /etc/nex-rcord/nex.env
sudo cp bots/nex-rcord/deploy/nex-rcord.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable nex-rcord
sudo systemctl restart rcord-server
journalctl -u nex-rcord -f
```

L’unité lance Nex depuis `/opt/nex-rcord` : le dossier `rcord_bot` posé à côté de `nex_rcord` est le SDK utilisé, et il passe devant une copie plus ancienne installée par `pip` dans le `venv`.

Dans `/etc/nex-rcord/nex.env`, laissez `NEX_TOKEN` vide et mettez `NEX_INSTANCE_URL=http://127.0.0.1:8080` (l’adresse d’écoute de `rcord-server`). L’unité lit le jeton du bot officiel par `LoadCredential=` dans `/var/lib/rcord/official-bot/token` : systemd le lit et le confie au seul service (`RCORD_BOT_TOKEN_FILE`), l’utilisateur `nex` n’a aucun droit sur les données de rcord.

L’unité suit `rcord-server.service` : `rcord-server.service` la tire (`Wants=`) et garde `RCORD_OFFICIAL_BOT_AUTOSTART=0` pour ne jamais lancer un second Nex ; `nex-rcord.service` démarre après lui (`After=`) et s’arrête ou redémarre avec lui (`PartOf=`), avec ses propres limites (`MemoryMax`, `TasksMax`). Au tout premier démarrage, le jeton n’existe pas encore quand Nex démarre : l’unité échoue puis réessaie 30 s plus tard. Pour ne pas lancer Nex sur une instance : `sudo systemctl mask nex-rcord`.

L’unité range les données dans `/var/lib/nex-rcord` et le journal dans `/var/log/nex-rcord`. Laissez donc `NEX_DATA_DIR` et `NEX_LOG_DIR` commentés dans `/etc/nex-rcord/nex.env`. `systemctl stop nex-rcord` envoie SIGTERM, que Nex traite comme Ctrl+C.

Si Nex s’arrête avec le code 3 parce qu’une autre copie tourne vraiment, l’unité abandonne après cinq essais (environ deux minutes et demie) ; arrêtez l’autre copie, puis `sudo systemctl reset-failed nex-rcord` et `sudo systemctl start nex-rcord`.

Pour mettre Nex à jour, relancez `deploy-pi.sh` : le code, le SDK et, si `pyproject.toml` a changé, les dépendances suivent, puis `rcord-server` redémarre et Nex avec lui (`PartOf=`). Pour ne mettre à jour que `yt-dlp` (YouTube change souvent, un `yt-dlp` ancien finit par ne plus rien lire) : `sudo /opt/nex-rcord/venv/bin/python -m pip install --upgrade yt-dlp`, puis `sudo systemctl restart nex-rcord`. À la main : recopiez `nex_rcord` et `rcord_bot`, relancez `sudo /opt/nex-rcord/venv/bin/python -m pip install --upgrade yt-dlp "Pillow>=12,<14" tzdata`, puis redémarrez l’unité. Sans Pillow, Nex ne démarre plus. Un Nex plus récent que son SDK refuse de démarrer (code 2) et l’écrit : « the installed rcord_bot SDK is older than this Nex ». Sous Windows, `run-nex.ps1` (et donc `run-local.ps1`) réinstalle le SDK dès que `sdk/python` a changé, et les dépendances dès que `pyproject.toml` a changé.

### Limites de l’unité et ffmpeg

L’unité borne Nex à `MemoryHigh=384M`, `MemoryMax=512M` et `TasksMax=128` (relevés en J51e pour `yt-dlp` et Pillow), et active `MemoryDenyWriteExecute=true`. Ces limites valent aussi pour les processus ffmpeg que Nex lance, un par serveur qui écoute de la musique avec ffmpeg :

- **Mémoire et tâches** : chaque ffmpeg ajoute sa mémoire et ses fils d’exécution à ceux de Nex, et `TasksMax` compte chaque fil. `systemctl status nex-rcord` affiche la consommation réelle (lignes `Memory` et `Tasks`) : relevez les deux limites si elle approche du plafond pendant que plusieurs serveurs écoutent de la musique.
- **`MemoryDenyWriteExecute`** : le réglage interdit de rendre exécutable une zone de mémoire écrite, et ffmpeg en hérite. L’encodage audio que Nex demande à ffmpeg n’en a pas besoin. Si, sous systemd seulement, le journal de Nex signale l’échec de ffmpeg alors que `ffmpeg -version` marche à la main, désactivez ce réglage (`MemoryDenyWriteExecute=false`), ou passez `NEX_FFMPEG=aucun`.

Pour changer une limite sans toucher au fichier livré : `sudo systemctl edit nex-rcord`, puis par exemple :

```ini
[Service]
MemoryMax=768M
TasksMax=192
```

et `sudo systemctl restart nex-rcord`. Sans ffmpeg (`NEX_FFMPEG=aucun`), la radio n’ajoute ni processus ni fil.

**Musique en ligne et moteur JavaScript** : l’unité pose `NEX_YTDLP_JS=aucun`. `yt-dlp` sait lancer un moteur JavaScript pour certaines vidéos de YouTube, mais un tel moteur compile du code en mémoire, ce que `MemoryDenyWriteExecute=true` interdit. Sans moteur, la recherche et la lecture marchent (essai du 6 décembre 2026 contre YouTube : premier son en moins de 2 s) ; si un jour des titres deviennent illisibles, installez `deno`, puis par `sudo systemctl edit nex-rcord` posez `Environment=NEX_YTDLP_JS=deno` et `MemoryDenyWriteExecute=false`. Chaque extraction lance un processus Python de plus pendant quelques secondes, deux au plus à la fois.

### Sonde de santé (`GET /health`)

Avec `HEALTHCHECK_PORT=8095` dans `nex.env`, Nex répond sur `http://127.0.0.1:8095/health` : `200` et `{"status": "ok", "latency_ms": 42, "guilds": 3, "version": "…"}` quand il est connecté, `503` et `"status": "unavailable"` sinon. La sonde n’a pas d’authentification et ne donne rien d’autre ; elle s’arrête avec Nex. Elle n’écoute que sur la machine, sauf `HEALTHCHECK_HOST` explicite. Exemple de contrôle : `curl -fsS http://127.0.0.1:8095/health`.

## Qui lance Nex ?

**Un seul Nex par instance rcord.** Depuis J51d-1, c’est `rcord-server` (ou `nex-rcord.service` sous systemd) qui le lance, sur la machine du serveur. Avant, l’administrateur de l’instance créait l’application, gardait le jeton et faisait tourner Nex sur cette machine ou sur un Pi voisin. Les propriétaires de serveurs ne lancent rien : ils invitent Nex avec le lien d’installation, puis le règlent avec `/config`.

Deux garde-fous empêchent qu’un même Nex tourne deux fois :

- **Même dossier de données** : un verrou exclusif (`nex.lock`) refuse le second lancement. Celui-ci s’arrête avec le code 3 et le message « Nex est déjà lancé sur cette machine… ».
- **Même jeton ailleurs** : au démarrage, rcord indique combien de sessions ce robot a ouvertes. Si une autre copie est déjà connectée, la nouvelle s’arrête aussitôt, avant de traiter le moindre message, avec le code 3 et le message « Une autre copie de Nex tourne déjà avec ce jeton… ». Aucun message n’est donc traité deux fois. Au-delà de deux sessions, rcord refuse la connexion (code 4014) et Nex s’arrête de la même façon.

Après une coupure réseau brutale, rcord garde l’ancienne session environ deux minutes (90 s sans battement de cœur) avant de la fermer : attendez ce délai avant de relancer Nex ailleurs. Quelqu’un qui veut son propre robot crée sa propre application ; il obtient un autre jeton et une copie indépendante, avec ses propres données.

## Configuration (`/config`, permission « Gérer le serveur »)

| Commande | Effet |
|---|---|
| `/config voir` | centre de contrôle éphémère : l’état de chaque réglage, modifiable sur place |
| `/config demarrage` | assistant en cinq étapes : langue, fuseau horaire, salon du journal, modules principaux, résumé |
| `/config logs [salon]` | salon du journal du staff (sans salon : désactivé) |
| `/config langue fr\|en` | langue du serveur (journal, messages publics) |
| `/config traduction aucun\|deepl\|libretranslate` | fournisseur de traduction, désactivé par défaut |
| `/config moderation paliers <valeur>` | sanctions automatiques, par exemple `3:timeout:1h, 5:kick, 7:ban` |
| `/config moderation expiration <jours>` | expiration des avertissements (`0` = jamais) |
| `/config moderation mp <oui\|non>` | message privé avant exclusion, bannissement, softban et exclusion temporaire |
| `/config moderation modele <texte>` | modèle de ce message ; variables `{serveur}`, `{action}`, `{raison}`, `{duree}`, `{moderateur}`, `{membre}` ; `defaut` pour revenir au texte d’origine. Sans modèle, le message donne le serveur, la sanction, la raison et la durée, sans nommer le modérateur |
| `/config moderation role-ajouter\|role-retirer <rôle>` | rôles modérateurs : ils ouvrent les commandes de modération, jamais `/config` |
| `/config diagnostic` | vérifie les intents, les permissions de Nex module par module (Gérer les salons, les permissions, le serveur, déplacer et rendre muets des membres), les salons réglés qui n’existent plus et les réglages incomplets ; le champ « Chaîne média et outils » donne la présence et la version de `yt-dlp`, de ffmpeg, de `Pillow` et de `tzdata`, et l’état du moteur JavaScript (actif, absent, ou désactivé sur le Pi) ; la ligne des vocaux temporaires nomme les permissions à accorder |
| `/config effacer-donnees` | propriétaire du serveur seulement, confirmation en deux étapes |

Le panneau `/config voir` s’ouvre sur un résumé et un menu de rubriques : **Journaux** (choix du salon textuel, ou désactivation), **Langue**, **Sanctions** (paliers, expiration et modèle par des fenêtres, message privé par un bouton), **Rôles modérateurs** (menu de rôles, 10 au plus), **Traduction**, **Diagnostic** et **Données** (effacement en deux étapes, propriétaire seulement). Puis viennent les rubriques de sécurité, **AutoMod**, **Anti-raid**, **Anti-nuke** et **Captcha**, celles d’accueil, **Arrivée**, **Départ**, **Autoroles**, **Règlement** et **Panneaux de rôles**, les rubriques **Niveaux**, **Économie**, **Tickets** et **Musique**, un menu **Communauté** (événements, suggestions, anniversaires, giveaways, vocaux temporaires) et un menu **Configuration** (**Fuseau horaire**, **Commandes perso**, **Salons stats**, **Thèmes**). Chaque changement met à jour le panneau sans nouveau message ; les sous-commandes restent disponibles pour aller vite.

Chaque membre choisit sa langue avec `/langue fr|en|reset`. Sans choix, il reçoit la langue du serveur ; sans réglage, le français.

## Sécurité (`/config`, permission « Gérer le serveur »)

| Commande | Effet |
|---|---|
| `/config automod voir` | panneau AutoMod : une fiche par règle (activation, action, limites, salons et rôles exemptés, modérateurs exemptés, journal) |
| `/config automod regle <règle> [actif] [action] [duree] [limite] [fenetre] [pourcentage] [journal] [moderateurs]` | règles `spam`, `doublons`, `mentions`, `majuscules`, `emojis`, `zalgo`, `invitations`, `liens`, `mots` ; actions `supprimer`, `avertir`, `exclure` (durée), `expulser` |
| `/config automod liste <invitations\|liens\|mots> <ajouter\|retirer\|vider> [valeur]` | serveurs autorisés, domaines autorisés (sous-domaines compris), mots interdits (joker `*` en début ou en fin) |
| `/config automod exemption <règle> <ajouter\|retirer> [salon] [role]` | 25 salons (une catégorie couvre ses salons, un salon couvre ses fils) et 20 rôles par règle |
| `/config automod tester <texte>` | aperçu éphémère : la règle qui bloquerait ce texte, sans rien publier ni sanctionner |
| `/config antiraid regler [actif] [arrivees] [secondes] [minutes] [age_compte] [action_jeune] [role_quarantaine]` | verrouillage des salons publics après X arrivées en Y secondes (défaut 10 en 5 s), levé après X minutes (défaut 10) ; comptes trop jeunes expulsés ou mis en quarantaine |
| `/config antiraid lever` | lève le verrouillage tout de suite |
| `/config antinuke [actif] [seuil] [secondes] [confiance] [retirer_confiance]` | désactivé par défaut ; membres de confiance |
| `/config captcha [actif] [salon] [role_non_verifie] [role_verifie] [alternative] [essais]` | captcha à l’arrivée dans un salon de vérification |

Repères :

- **AutoMod** : un message retiré laisse un avis de 10 s qui mentionne l’auteur (aucun avis dans un fil). Les règles de contenu valent aussi pour un message modifié. Au plus une sanction par membre et par règle toutes les 30 s : les messages suivants sont supprimés sans nouveau cas. Les robots, le propriétaire et les administrateurs ne sont jamais filtrés ; les modérateurs ne le sont pas par défaut. Les mots interdits déjouent accents, l33t (`c0nn4rd`), ponctuation (`c.o.n`) et lettres répétées (`cooonnard`). Le panneau propose aussi **Tester un texte**.
- **Anti-raid** : Nex retire « Envoyer des messages » à `@everyone` dans les salons textuels et forums visibles de tous. Les salons privés, le salon du journal, le salon de vérification et les salons déjà verrouillés par `/mod lock` ne sont pas touchés. À la levée, chaque salon retrouve ses permissions d’origine. Les arrivées d’un raid ne reçoivent ni message d’accueil ni message de départ.
- **Anti-nuke** : Nex lit le journal d’audit toutes les 10 s. Quand un même membre crée ou supprime en masse des salons, des rôles ou des webhooks, Nex lui retire ses rôles dangereux s’ils sont sous le sien, écrit au journal et envoie un MP en texte seul au propriétaire. Nex et le propriétaire ne sont jamais visés. De son côté, rcord laisse passer 20 suppressions de salons, de rôles ou de webhooks d’affilée par personne et par serveur, puis une toutes les 2 secondes : cela réduit ce qui peut disparaître avant que Nex agisse, sans l’empêcher.
- **Captcha** : il exige un salon de vérification ; **Préparer le salon** du panneau le réserve au rôle non vérifié. Chaque arrivant reçoit dans ce salon une image PNG avec un code de 2 min : il le tape dans le salon (le message est effacé aussitôt) ou ouvre **Répondre**. **Je ne peux pas lire l’image** pose une question en toutes lettres, différente du code. Cette alternative est **plus facile à contourner par un robot que l’image** : désactivez-la (`alternative:false`) si votre serveur est ciblé. Après la dernière tentative ou l’expiration, le membre est expulsé sans message de départ. Le panneau affiche les réussites, échecs et expulsions.

## Accueil et rôles (`/config`, permission « Gérer le serveur »)

| Commande | Effet |
|---|---|
| `/config accueil arrivee\|depart [actif] [salon] [mode] [texte] [fond]` | message d’arrivée ou de départ : `texte`, `embed` ou `carte` (PNG) ; fond d’image facultatif |
| `/config accueil mp [actif] [texte]` | MP de bienvenue, en texte seul |
| `/config accueil tester <arrivee\|depart>` | publie le message pour vous, sans rôle ni captcha |
| `/config autoroles <voir\|ajouter\|retirer> [role] [mode] [delai]` | modes `immediat`, `differe` (1 min à 7 jours), `apres-captcha`, `apres-reglement` ; 10 autoroles au plus |
| `/config reglement [salon] [titre] [texte] [publier]` | règlement avec le bouton « J’ai lu et j’accepte » |
| `/config panneaux-roles voir` | liste et constructeur des panneaux, avec aperçu en direct |
| `/config panneaux-roles creer <titre> [description] [style] [choix_unique] [maximum] [role_requis]` | 25 panneaux de 20 rôles au plus, en boutons ou en menu |
| `/config panneaux-roles publier <numero> [salon]` | publie le panneau, ou le met à jour sur place s’il l’est déjà |
| `/config role-masse <ajouter\|retirer\|arreter> [role] [cible]` | sur `tous`, `humains` ou `robots`, en tâche de fond, une seule à la fois par serveur |

Repères :

- **Variables** : `{member}` (mention à l’arrivée, pseudo au départ), `{username}`, `{server}`, `{count}`, `{number}` (`1er`, `152e` ; `1st`, `152nd`). Le texte est tronqué à 2 000 caractères.
- **Fond d’une carte** : seule une adresse `http` ou `https` publique est récupérée (2 Mo au plus) ; une adresse privée, une redirection ou une image illisible laissent le fond uni.
- **Aperçu** : éphémère en texte et en embed. En mode carte, rcord refuse un fichier dans une réponse éphémère (`40111`) : l’aperçu est publié dans le salon, avec **Fermer**, et s’efface au bout de 10 min.
- **Captcha et accueil** : un membre soumis au captcha est accueilli après sa vérification ; un membre expulsé par le captcha ou l’anti-raid ne reçoit pas de message de départ.
- **Autoroles différés** : ils survivent à un redémarrage de Nex, sont annulés si le membre part, et remplacés s’il revient.
- **Règlement et panneaux** : les boutons publiés n’expirent pas. Un clic sur un bouton de panneau ajoute le rôle, un second le retire. Dans le menu, choisir un rôle détenu le retire. **Choix unique** remplace l’ancien rôle ; **Rôle requis** ne vaut que pour ajouter. Aucun rôle sensible (administration, modération, gestion) n’est accepté.
- **Rôle de masse** : Nex attend sur `429` et s’arrête au premier `403`, puis publie un compte rendu dans le salon.

## Niveaux et XP (`/xp`)

Le système est désactivé par défaut : `/xp config general actif:oui` l’active. Toutes les commandes sont des commandes slash ou des composants ; aucune n’a de préfixe.

| Commande | Permission | Effet |
|---|---|---|
| `/xp rang [membre]` | tous | carte de rang PNG de 900 × 280 publiée dans le salon, avec **Fermer** |
| `/xp classement [type] [periode]` | tous | classement éphémère : `xp`, `vocal` ou `messages`, sur `semaine`, `mois` ou `total`, 10 par page, filtres et pages modifiés sur place |
| `/xp fond [couleur] [url] [reinitialiser] [membre]` | tous (« Gérer le serveur » pour le fond d’un autre) | fond de votre carte : `#RRGGBB`, adresse `https://` d’un domaine autorisé ou retour au fond par défaut, avec un aperçu public à appliquer |
| `/xp add <membre> <quantite>` | Gérer le serveur | ajoute ou retire de l’XP (jamais sous 0), après confirmation |
| `/xp set <membre> [xp] [niveau]` | Gérer le serveur | fixe l’XP ou le niveau, après confirmation |
| `/xp reset [membre]` | Gérer le serveur | remet à zéro un membre, ou tout le serveur, après confirmation |
| `/xp transfer <source> <cible>` | Gérer le serveur | déplace l’XP, les messages et le temps vocal d’un compte à l’autre |
| `/xp recompenses <voir\|ajouter\|retirer\|mode\|synchroniser> [niveau] [role] [mode]` | Gérer le serveur | rôles de récompense, 25 au plus, en mode `cumuler` ou `remplacer` |
| `/xp config general [actif] [formule] [base] [facteur] [gain_min] [gain_max] [delai] [anti_farm]` | Gérer le serveur | formule, gains par message, délai entre deux gains, anti-farm |
| `/xp config vocal [actif] [xp]` | Gérer le serveur | XP par minute en vocal |
| `/xp config multiplicateurs [valeurs] [retirer] [booster] [vider]` | Gérer le serveur | bonus par rôle, salon ou catégorie |
| `/xp config exclusions <voir\|ajouter\|retirer> [salon] [role]` | Gérer le serveur | salons, catégories et rôles qui ne gagnent rien |
| `/xp config annonces [mode] [salon] [style] [texte]` | Gérer le serveur | annonces de passage de niveau |
| `/xp config classement-auto [salon] [desactiver]` | Gérer le serveur | classement publié et tenu à jour dans un salon |

Les mêmes réglages s’ouvrent aussi dans `/config voir`, rubriques **Niveaux**, **Multiplicateurs**, **Récompenses** et **Annonces**, et se modifient sur place.

Repères :

- **Messages** : de 15 à 25 XP par message par défaut, une fois par minute et par membre. Un message bloqué par l’AutoMod ne rapporte rien. Avec l’anti-farm (actif par défaut), un message de moins de 3 lettres, ou identique au précédent, compte dans les statistiques mais ne rapporte pas d’XP.
- **Vocal** : 10 XP par minute par défaut, seulement s’il y a au moins deux humains actifs dans le salon (ni micro coupé, ni sourdine, ni auditeur de scène). Les minutes sont comptées dans tous les cas. Il faut l’intent **États vocaux**, et que Nex voie le salon : rcord ne lui dit pas qui se trouve dans un salon vocal qui lui est caché, et ces minutes-là ne comptent pas.
- **Formules** : `lineaire`, où le niveau suivant coûte (niveau + 1) × base, avec une base de 300 par défaut et d’au moins 10 ; ou `exponentielle`, où il coûte base × facteur^niveau, avec un facteur de 1,0 à 2,0. Avant tout changement, Nex affiche le tableau des paliers avant et après, et le nombre de membres dont le niveau change. Les niveaux sont recalculés à la confirmation.
- **Multiplicateurs** : `<@&123>:1.5, <#456>:0,5, booster:2`, virgule ou point, de 0,1 à 5. Le meilleur bonus de rôle est multiplié par celui du salon, ou à défaut par celui de sa catégorie. rcord n’a pas de boost de serveur : `booster` désigne le rôle choisi avec `booster:`.
- **Récompenses** : en mode `cumuler`, le membre garde tous les rôles atteints ; en mode `remplacer`, il ne garde que le plus haut. Un rôle de récompense doit être placé sous celui de Nex et ne porter aucune permission sensible ni aucune permission que Nex n’a pas. Nex le refuse dès le réglage. Quand un membre perd des niveaux, ses rôles sont resynchronisés.
- **Annonces** : désactivées, dans le salon du message (par défaut), dans un salon dédié, ou en MP (texte seul). Variables : `{user}`, `{username}`, `{level}`, `{old_level}`, `{server}`, `{xp}`, `{next}`. Le style `embed` ajoute une barre de progression. Les changements faits par `/xp add`, `/xp set`, `/xp reset` et `/xp transfer` ne sont pas annoncés.
- **Fond de carte** : une adresse doit être en `https://`, sur le port 443, sur un domaine de `NEX_XP_IMAGE_HOSTS`, et pointer vers une adresse publique. Les redirections sont refusées et l’image fait 5 Mo au plus. Pour utiliser une image envoyée sur rcord, faites un clic droit sur **votre** message qui la contient, puis **Applications › Fond de carte XP**. Les aperçus sont publiés dans le salon, car rcord refuse un fichier dans une réponse éphémère (`40111`), et s’effacent au bout de 10 min.
- **Classement automatique** : il est publié dans le salon choisi, puis modifié au plus toutes les 5 minutes, et seulement s’il a changé.

## Économie, boutique, bourse et casino (`/eco`, `/boutique`, `/bourse`, `/casino`)

L’économie est désactivée par défaut : `/eco admin`, ou la rubrique **Économie** de `/config voir`, l’active. Chaque serveur a ses comptes, sa boutique, ses cours et ses statistiques de jeu. La monnaie est virtuelle : elle ne s’achète pas et ne se revend pas.

| Commande | Permission | Effet |
|---|---|---|
| `/eco profil [membre]` | tous | portefeuille, banque, patrimoine, métier, place au classement, prison ; boutons de dépôt et de retrait |
| `/eco daily` | tous | récompense quotidienne, 250 par défaut, avec un bonus de série |
| `/eco work` | tous | salaire du métier, une fois par heure par défaut |
| `/eco metier` | tous | choix du métier, avec un aperçu du salaire |
| `/eco crime` | tous | gain de 300 à 900, ou amende et prison |
| `/eco rob <membre>` | tous | vole une part du portefeuille d’un membre, ou amende et prison |
| `/eco pay <membre> <montant>` | tous | virement du portefeuille vers un membre |
| `/eco deposer [montant]` / `/eco retirer [montant]` | tous | montant, `2k`, `moitié` ou `tout` (par défaut) |
| `/eco historique [page]` | tous | vos mouvements, gardés 90 jours |
| `/eco classement [page]` | tous | patrimoine : portefeuille, banque et valeur des placements |
| `/eco admin` | Gérer le serveur | panneau en sept pages : résumé, général, revenus, virements, casino, boutique, bourse |
| `/boutique voir [categorie] [page]` | tous | articles par catégorie, achat par le menu |
| `/boutique acheter <article>` | tous | nom ou `#numéro`, avec autocomplétion |
| `/boutique ajouter-article <nom> <prix> [type] [categorie] [description] [stock] [role] [duree] [valeur]` | Gérer le serveur | types `objet`, `role`, `role-temporaire`, `conso-xp`, `conso-argent` et `conso-prison` |
| `/boutique inventaire` | tous | vos objets et vos rôles temporaires, avec leur échéance |
| `/boutique utiliser <article>` | tous | consomme un objet |
| `/bourse marche` | tous | cours des 9 actifs et dernier événement |
| `/bourse acheter <actif> [quantite] [montant]` | tous | une quantité (6 décimales au plus) ou un montant à investir |
| `/bourse vendre <actif> [quantite]` | tous | `tout` par défaut |
| `/bourse portefeuille` | tous | placements, valeur et résultat |
| `/bourse graphique <actif>` | tous | graphique PNG publié dans le salon, avec **Fermer** |
| `/casino menu` | tous | règles, table des gains et un bouton par jeu |
| `/casino blackjack <mise>` | tous | tirer, rester, doubler, séparer une paire (une fois par partie, mise doublée, as séparés servis d’une carte, 21 après séparation payé 1 pour 1) |
| `/casino roulette <mise> [pari]` | tous | `rouge`, `noir`, `pair`, `impair`, `manque`, `passe` ou un numéro de 0 à 36 |
| `/casino machine <mise>` | tous | trois rouleaux |
| `/casino pile-ou-face <mise> [cote] [adversaire]` | tous | seul, ou en duel tout ou rien contre un membre |
| `/casino course <mise> <cheval>` | tous | course de 6 chevaux, gain ×5 |
| `/casino stats [membre]` | tous | parties, victoires, total misé, gains nets, plus gros gain |

Repères :

- **Soldes** : jamais négatifs, plafonnés à 1 000 milliards dans le portefeuille comme dans la banque. Chaque mouvement est inscrit au journal.
- **Quotidien** : un bonus de 10 % par jour consécutif, jusqu’à +70 %, réglable (0 le désactive). La série se perd après 48 h sans récompense.
- **Métiers** : huit métiers, un niveau tous les 10 travaux jusqu’au niveau 10, +5 % de salaire par niveau. Changer de métier remet la progression à zéro. Environ un travail sur trois apporte un événement : pourboire, prime, salaire doublé, mauvaise journée ou amende.
- **Crime et vol** : par défaut, le crime échoue une fois sur deux, et le vol réussit 4 fois sur 10 et prend jusqu’à 30 % du portefeuille. Un échec coûte 15 % du portefeuille et 10 min de prison. En prison, plus de travail, de crime ni de vol ; un article `conso-prison` de la boutique libère tout de suite. La banque est à l’abri des vols.
- **Délais** : de 30 s à 7 jours, réglés à la page **Revenus** de `/eco admin`.
- **Virements** : la page **Virements** règle une taxe en %, détruite, un plafond glissant sur 24 h et un âge minimal du compte rcord de l’expéditeur. Les administrateurs sont exemptés de l’âge minimal. Aucun virement vers soi-même ni vers un robot.
- **Rôles vendus** : un rôle doit être placé sous celui de Nex et ne porter aucune permission sensible ni aucune permission que Nex n’a pas ; Nex doit avoir « Gérer le serveur ». Nex le vérifie à la création de l’article, puis à chaque achat. Si le rôle ne peut pas être donné, l’achat est remboursé et le stock rétabli.
- **Rôles temporaires** : un nouvel achat prolonge l’échéance. Le retrait survit à un redémarrage de Nex ; en cas d’erreur, Nex réessaie avec un délai croissant, puis abandonne après 24 tentatives.
- **Consommables** : `conso-xp` donne de l’XP par le système de niveaux, qui doit être actif ; `conso-argent` donne un montant tiré entre les deux bornes de `valeur` (`100-500`) ; `conso-prison` libère de prison.
- **Bourse** : les cours sont propres au serveur, avec un nouveau point toutes les 30 min, et 48 points gardés. Un événement (krach, envolée, stabilisation) survient environ une fois sur huit. L’achat arrondit au-dessus et la vente au-dessous : un aller-retour ne crée jamais d’argent.
- **Casino** : mises de 10 à 100 000 par défaut, réglables à la page **Casino**. La mise est prélevée avant la partie, et un double clic n’a pas d’effet. Une partie de blackjack sans coup pendant 5 min est conclue (Nex reste à votre place). Une roulette sans pari et un duel sans réponse sont remboursés au bout de 2 min. Une seule course à la fois par salon. Chaque fiche porte le rappel « Jeu responsable ».

## Musique et radio (`/music`)

Nex joue dans un salon vocal par serveur, sur plusieurs serveurs à la fois. `/music play` est l’entrée principale : un nom (« daft punk around the world ») est cherché sur YouTube, un lien YouTube, SoundCloud ou Bandcamp est lu tel quel, une playlist est ajoutée d’un coup. Le lecteur publié dans le salon montre la pochette, l’auteur, la durée, une barre de progression rafraîchie au plus une fois toutes les 4 s, qui a demandé le titre, et les boutons pause, passer, arrêter, répéter, mélanger, ±10 s, volume ±, j’aime, **Ajouter un titre**, file et quitter, avec un menu de filtres.

| Commande | Permission | Effet |
|---|---|---|
| `/music play <titre>` | tous | nom à chercher, lien YouTube, SoundCloud ou Bandcamp, playlist, station (`station:lofi`), fichier du dossier de musique, morceaux aimés ou flux `https://` direct ; autocomplétion |
| `/music search <requete> [source]` | tous | les cinq premiers résultats de YouTube ou de SoundCloud dans un menu, pour choisir |
| `/music radio [station]` | tous | les stations intégrées ; sans station, un menu |
| `/music join [salon]` / `/music leave` | tous | fait venir ou partir Nex ; un changement de salon garde la file et le volume |
| `/music skip`, `/music stop`, `/music clearqueue` | tous | direct pour l’auteur du morceau, le rôle DJ et le staff ; sinon vote de la moitié des auditeurs, arrondie au-dessus |
| `/music loop [mode]`, `/music shuffle` | tous | répète le titre, la file, ou rien ; mélange la file |
| `/music seek <position>` | tous | `83`, `1:23` ou `1:02:03` |
| `/music nowplaying`, `/music queue [page]` | tous | lecteur dans ce salon, file paginée |
| `/music remove <position>`, `/music move <de> <vers>` | tous | vos propres morceaux ; tous pour le rôle DJ et le staff |
| `/music volume [valeur]` | tous | 0 à 200 %, 100 % par défaut (niveau d’origine), gardé par serveur |
| `/music filter <filtre>` | tous | `aucun`, `bassboost`, `nightcore` (×1,25) |
| `/music playlist [nom]` | tous | vos playlists (10, de 100 morceaux) et vos 200 morceaux aimés, propres au serveur |
| `/music djrole [role]`, `/music idle <delai>` | Gérer le serveur | rôle DJ ; départ automatique, 3 min par défaut, de 30 s à 1 h |

Repères :

- **Contrôles** : il faut être dans le même salon vocal que Nex. Le staff est l’administration, Gérer le serveur, Gérer les salons ou Déplacer des membres. Les auditeurs en sourdine ne votent pas.
- **Musique en ligne** : demande `yt-dlp` et ffmpeg. Une playlist est plafonnée à 50 titres et un titre à `NEX_MUSIC_MAX_MINUTES` (180 min par défaut) ; le message dit ce qui a été écarté. Le lien de flux, qui expire, n’est résolu qu’au moment de jouer le titre. Spotify, Deezer et Apple Music ne sont pas pris en charge : ces services ne donnent pas de flux lisible sans compte, et le message le dit.
- **Sécurité de la musique en ligne** : `yt-dlp` est lancé sans interpréteur de commandes, en liste d’arguments, avec `--` devant ce que le membre a écrit ; une saisie qui commence par `-` est refusée, les fichiers de configuration de `yt-dlp` sont ignorés et seuls les extracteurs YouTube, SoundCloud et Bandcamp sont permis. Nex tire le flux lui-même, en HTTPS vérifié, après avoir refusé les adresses privées, locales et de métadonnées à chaque redirection ; ffmpeg ne reçoit qu’un tube, jamais une adresse ni un chemin. Extraction et lecture ont un délai maximal, deux extractions au plus tournent à la fois.
- **Volume** : 100 % est le niveau d’origine. À 100 % sans filtre, un flux déjà en Opus est recopié sans réencodage. Une instance d’avant J51e garde le niveau entendu : la migration v10 double la valeur enregistrée (50 % devient 100 %).
- **Stations** : quatre boucles Ogg Opus synthétisées et livrées avec Nex (lofi calme, pluie, vagues, carillon).
- **Dossier de musique** : `NEX_MUSIC_DIR` (par défaut `data/musique`), sous-dossiers compris ; Nex n’en sort jamais.
- **Flux HTTPS direct** : Nex résout l’adresse, refuse les adresses privées ou locales, se connecte à l’adresse vérifiée avec un certificat TLS valide et lit le flux lui-même. Un flux coupé est repris jusqu’à 3 fois, puis le morceau est passé.
- **Sans ffmpeg** : la musique en ligne est refusée avec un message clair ; le volume et le filtre sont enregistrés, mais seuls 100 % (niveau d’origine) et 0 % (silence) s’entendent. Le lecteur, la commande et `/config diagnostic` le disent.
- **Quand la musique en ligne échoue** : `/music play` et `/music search` disent pourquoi, en français ou en anglais, et quoi faire : ffmpeg absent (avec la commande d’installation), `yt-dlp` absent ou coupé par `NEX_YTDLP`, titre de YouTube qui exige un moteur JavaScript absent ou désactivé (essayer un autre titre ou SoundCloud ; `NEX_YTDLP_JS`), `yt-dlp` dépassé (le mettre à jour). Un échec sans cause reconnue le dit aussi et renvoie au journal de Nex, où la fin de la sortie de `yt-dlp` est écrite ; jamais de trace Python dans le salon.
- **Départ automatique** : quand plus personne n’écoute, ou que rien ne joue, Nex quitte le salon après le délai choisi.

## Tickets (`/ticket`)

`/ticket setup` (Gérer le serveur), aussi accessible par la rubrique **Tickets** de `/config voir`, règle les catégories (10 au plus) : nom, émoji, description, rôle du staff, catégorie de salons et jusqu’à 5 questions de formulaire. Le même panneau choisit le salon des journaux et publie le panneau d’ouverture.

- **Ouverture** : un bouton par catégorie (un menu au-delà de 5). Le formulaire s’ouvre s’il a des questions. Nex crée `ticket-0042`, donne l’accès à lui-même, au rôle du staff et à l’auteur, puis retire la vue à @everyone, avant d’écrire quoi que ce soit. Un ticket ouvert par membre et par catégorie ; les numéros sont tirés d’un compteur par serveur.
- **Suivi** : **Prendre en charge** et **Libérer** pour le staff ; Nex note la première réponse du staff.
- **Fermeture** : l’auteur ou le staff, avec une raison facultative. L’auteur passe en lecture seule. Le transcript HTML autonome (texte échappé, sans script ni image distante) part en pièce jointe dans le salon des journaux, et l’auteur reçoit un résumé en message privé, en texte seul. Le staff peut **Rouvrir** pendant 10 minutes ; le salon est ensuite supprimé, même après un redémarrage de Nex, mais jamais avant que son transcript soit envoyé. Un ticket marqué 18+ ne laisse aucun transcript dans un salon des journaux qui ne l’est pas : le journal le dit, et le salon est supprimé quand même.
- **Statistiques** : `/ticket stats [periode]` (Gérer les salons ou Gérer le serveur) : tickets ouverts, fermés, délai moyen de première réponse et de résolution, par membre du staff et par catégorie.

## Communauté (`/giveaway`, `/evenement`, `/suggestion`, `/birthday`, vocaux temporaires)

Les cinq rubriques sont dans le groupe **Communauté** de `/config voir` (Gérer le serveur). Les panneaux publics (giveaway, événement, suggestion, contrôle d’un vocal) sont de vrais messages du salon, à boutons persistants : ils marchent des semaines après, même après un redémarrage de Nex. La commande qui les publie répond en éphémère. Tout message privé de Nex est en texte seul.

- **Fuseau horaire** : un par serveur, partagé par les événements et les anniversaires (`Europe/Paris` par défaut), réglé dans la rubrique **Événements**. Tout nom IANA est accepté, sans souci de casse, d’espaces ou de tirets (`new york`, `Tokyo`, `america/sao_paulo`), ainsi que `UTC+HH:MM` ; `/time fuseau` propose les fuseaux au fil de la frappe avec leur heure locale. Les dates des panneaux d’événements et de giveaways sont des horodatages : chaque lecteur les voit dans son propre fuseau, avec le délai restant.
- **Giveaways** : `/giveaway creer prix duree gagnants [salon] [niveau] [vocal] [messages] [anciennete] [role]` ouvre un brouillon où régler les bonus de chances par rôle (×2 à ×10) avant de publier. Boutons **Participer** et **Quitter**, compteur rafraîchi au plus toutes les 10 s. Conditions vérifiées à la participation et au tirage, tirage pondéré sans doublon, fait à l’échéance même après un redémarrage, résultats republiés si le message a été supprimé. `/giveaway modifier`, `end`, `list` et `reroll [gagnants]` (sans reprendre un gagnant, avec les poids du tirage) sont réservés à Gérer le serveur ou au rôle des giveaways.
- **Événements** : `/evenement creer titre date [description] [places] [salon] [lieu]`, date au format `JJ/MM/AAAA HH:MM` dans le fuseau du serveur. Boutons **Présent**, **Peut-être**, **Absent** (un second clic retire la réponse). Avec des places, les suivants passent en liste d’attente et le premier est promu, par MP, quand une place se libère. Rappels en MP 1 h et 10 min avant, une seule fois. `/evenement liste` et `/evenement annuler [raison]` ; l’organisateur voit le résumé des participants.
- **Suggestions** : salon réglé dans la rubrique, puis `/suggestion creer texte` (10 à 1 000 caractères, une par minute). Votes ✅/❌ modifiables et retirables, compteurs sur les boutons. Le bouton **Staff** (Gérer le serveur, Gérer les messages ou rôle du staff) change le statut avec une raison et prévient l’auteur par MP (désactivable). `/suggestion top [statut] [miennes]`.
- **Anniversaires** : `/birthday menu` (date `JJ/MM` ou `JJ/MM/AAAA`, 31/04 et 30/02 refusés, 29/02 fêté le 28 les années non bissextiles) et `/birthday liste` (10 par page, âge quand l’année est connue). Annonce dans le salon à l’heure réglée, rattrapée le jour même après un arrêt ; le rôle du jour, validé comme tout rôle attribué par Nex, est retiré le lendemain.
- **Vocaux temporaires** : rejoindre un salon hub (5 au plus) crée un salon vocal nommé d’après le modèle (`{user}`, `{game}`) et y déplace le membre, avec en option un salon texte privé pour les présents. Le panneau publié dans le chat du salon offre **Verrouiller**, **Masquer**, **Limite**, **Renommer**, **Mute All** et **Transférer**, au propriétaire et à Gérer les salons, sans écraser les autres réglages du salon. Le salon est supprimé quand il se vide. `{game}` devient le jeu que le membre partage sur les serveurs au moment où son salon est créé (Paramètres → Confidentialité de l’activité → « Partager l’activité sur les serveurs ») ; il vaut « Discussion » sans jeu partagé, pour une personne invisible, et toujours quand Nex n’est pas le bot officiel de l’instance, seul robot autorisé à lire cette activité. Une limite propre à rcord : rcord interdit à un robot de déplacer le propriétaire du serveur ou un membre placé au-dessus de son rôle : ce membre reçoit un MP qui l’explique (une fois par heure).
- **Permissions des vocaux temporaires** : le rôle de départ du bot officiel (voir, écrire, joindre des fichiers, réagir) n’est pas élargi. Tant qu’aucun salon hub n’est réglé, Nex ne demande rien. Dès qu’un hub existe, il lui faut **Gérer les salons**, **Gérer les permissions** et **Déplacer des membres** sur le serveur, sans surcharge qui les lui retire sur le hub ou sa catégorie : `/config diagnostic` et la rubrique nomment exactement ce qui manque et où l’accorder (Paramètres du serveur → Rôles → rôle de Nex, ou permissions de la catégorie). Si rcord refuse la création (403), le membre reçoit un MP, le salon du journal du staff reçoit une fiche « Vocaux temporaires bloqués » avec les permissions à accorder (une fois par heure et par serveur) et le journal de Nex garde un avertissement.

## Jeux et sondages (`/fun`)

| Commande | Effet |
|---|---|
| `/fun 8ball <question>` | une réponse parmi douze |
| `/fun choix <options>` | 2 à 25 choix séparés par des virgules ou des `\|` |
| `/fun piece` | pile ou face |
| `/fun de [faces] [nombre]` | 1 à 10 dés de 2 à 100 faces, 6 par défaut |
| `/fun nombre [min] [max]` | nombre entier au hasard, de 1 à 100 par défaut |
| `/fun calin <membre>` | câlin public, sans mention de rôle |
| `/fun sondage <question> <reponses> [duree] [multiple]` | sondage publié dans le salon (`multiple:oui` laisse chaque membre cocher plusieurs réponses, bouton **Votants**) : 2 à 10 réponses séparées par des `\|`, de 1 h à 7 jours (24 h par défaut), 25 ouverts au plus par serveur |
| `/fun pfc [adversaire] [coup]` | pierre-feuille-ciseaux contre Nex, ou duel contre un membre |

Le sondage est un vrai message du salon, à boutons persistants : il survit à un redémarrage de Nex. Chaque membre a une voix ; cliquer sur une autre réponse change le vote, recliquer la même le retire. Les compteurs se mettent à jour quelques secondes après, sans dépasser la cadence permise par rcord. **Clore** est réservé à l’auteur et à Gérer les messages ; à l’échéance, Nex clôt le sondage et affiche le résultat. La question et les réponses passent par l’AutoMod.

En duel, l’adversaire reçoit **Accepter** et **Refuser** ; chaque joueur choisit son coup en secret, par une réponse éphémère. Sans réponse en deux minutes, le duel expire proprement et le message le dit.

`/team [nombre] [taille]` (la même commande que `/fun equipes`) répartit au hasard les membres de votre salon vocal en équipes : donnez le nombre d’équipes ou leur taille, pas les deux.

## Commandes personnalisées (`/perso`, rubrique **Commandes perso**)

Gérer le serveur crée jusqu’à 50 commandes depuis `/config voir` › **Configuration** › **Commandes perso** : nom, mot déclencheur facultatif, réponse en texte ou en embed coloré (`#RRGGBB`), rôle facultatif. Le panneau est paginé : les 50 commandes s’y modifient et s’y suppriment.

- **Utilisation** : `/perso <nom> [arguments]`, avec autocomplétion, marche toujours. Le mot déclencheur (par exemple `!regles`) marche aussi en début de message, si Nex a l’intent **Contenu des messages** ; il ne peut pas contenir `%`.
- **Variables** : `{args}` (le texte qui suit), `{random:1-6}` (nombre au hasard), `{choose:a|b|c}` (2 à 20 choix). Une variable n’est lue qu’une fois : le texte apporté par `{args}` n’est jamais réinterprété, et 25 variables au plus sont lues par réponse.
- **Mentions** : `@everyone`, `@here` et les mentions de rôle ne notifient jamais personne.
- **Rôle** : une commande peut ajouter ou retirer un rôle à celui qui la lance. Le rôle suit la règle de délégation de Nex : aucune permission sensible, placé sous le rôle de Nex et sous le vôtre, avec des permissions que vous et Nex détenez.
- **Garde-fous** : jamais déclenchée par un robot, un webhook ou un message bloqué par l’AutoMod ; 3 s entre deux déclenchements par salon, 5 s par membre ; texte et arguments filtrés par l’AutoMod.

## Salons de statistiques (rubrique **Salons stats**)

Nex crée, dans une catégorie « 📊 Statistiques », des salons vocaux que les membres voient sans pouvoir s’y connecter : **Membres**, **Humains**, **En ligne** (un total anonyme relevé toutes les cinq minutes, qui ne compte pas les personnes invisibles), **Robots**, **En vocal** (`🔊 • En vocal : N`) et **Objectif** (`🎯 • Objectif : 150/200`, puis 🎉 une fois atteint). Les noms suivent les arrivées, les départs et les vocaux, à raison de deux renommages au plus toutes les 10 minutes par salon : rcord limite les renommages, et Nex attend plutôt que d’être refusé. Le compteur « En ligne » de Discord n’existe pas : rcord ne transmet pas les présences aux robots, et la rubrique le dit. Supprimer un salon de statistiques à la main le retire de la liste.

## Thèmes de serveur (rubrique **Thèmes**)

Trois thèmes, **Communauté**, **Gaming** et **Études et dev**, créent des rôles (sans aucune permission), des catégories et des salons. L’aperçu liste ce qui serait créé et ce qui existe déjà ; **Confirmer** lance le déploiement. Un thème ne supprime et ne modifie jamais rien : un rôle ou un salon du même nom (accents, casse et emoji ignorés) est laissé tel quel. Un seul déploiement à la fois par serveur ; Nex respecte les limites de débit de rcord, s’arrête proprement s’il perd une permission et publie un rapport : éléments créés, ignorés, en échec. La rubrique garde l’historique des derniers déploiements. Depuis J51e, les salons d’accueil (bienvenue, règlement, annonces) sont créés en lecture seule, marqués 🔒 dans l’aperçu : seuls le rôle d’équipe du thème et Nex y écrivent, par des surcharges posées sur ces seuls salons neufs. Nex demande pour cela « Gérer les rôles » en plus de « Gérer le serveur » et « Gérer les salons » ; si une surcharge échoue, le rapport nomme le salon resté ouvert.

## Utilitaires

| Commande | Effet |
|---|---|
| `/ping` | latence du gateway et durée de fonctionnement, en éphémère |
| `/profil [membre]` | carte de profil : niveau et économie seulement si ces modules sont actifs sur le serveur, anniversaire s’il est connu |
| `/info bot` | version, serveurs, commandes et menus enregistrés |
| `/info serveur` | propriétaire, membres (humains, robots), salons, membres en vocal, rôles |
| `/info membre [membre]` | compte, arrivée sur le serveur, rôles |
| `/info avatar [membre]` | avatar en grand, ou un message clair s’il n’y en a pas |
| `/info banniere [membre]` | bannière du profil, ou un message clair s’il n’y en a pas |

## Absence, statistiques, résumé et IA (`/afk`, `/stats`, `/recap`, `/ask`) et outils (`/timer`, `/remind`, `/time`, `/calc`, `/convert`, `/rate`)

Depuis J51d-2, ces fonctions n’existent plus que dans Nex : le client rcord ne garde que ses commandes intégrées (`/status`, `/note`, `/password`, `/diagnostics`, `/shrug`, `/tableflip`, `/unflip`, `/me`, `/spoiler`), qu’aucune commande racine de Nex ne doit reprendre (test `test_no_root_command_shadows_a_command_built_into_the_rcord_client`). Fiche : `docs/parite/echo-vers-nex.md`. Toutes marchent dans un serveur ; celles marquées MP marchent aussi en message privé avec Nex. Les noms français courants (`/absent`, `/minuteur`, `/rappel`, `/math`, `/heure`…) sont des alias de recherche de `/help`.

| Commande | Effet |
|---|---|
| `/afk activer [raison] [duree]`, `fin`, `mentions` (MP) | absence jusqu’au prochain message ; qui vous mentionne (directement ou par un de vos rôles) reçoit un avis sans notification, supprimé après 30 s ; au retour, un bouton liste les mentions manquées avec un lien vers chacune |
| `/stats moi` (MP), `salon`, `serveur`, `effacer` (MP) | messages et temps vocal (à la seconde) des 7 ou 30 derniers jours, jour et heure la plus active dans le fuseau du serveur ; seuls les salons que vous voyez comptent ; `effacer` supprime vos statistiques |
| `/recap [nombre] [ia]` | résumé des 20, 50 ou 100 derniers messages : participants, liens, questions, pièces jointes, intégrations ; `ia` passe par l’IA de l’instance, sauf dans un salon 18+ dont les messages n’y partent jamais |
| `/ask question` (MP) | question à l’IA locale de l’instance (Panneau Admin) ou, si l’administrateur l’a choisi, à un fournisseur externe (ci-dessous) ; sans IA, Nex l’explique |
| `/timer lancer duree [nom] [ici]`, `liste`, `pause`, `reprendre`, `prolonger`, `arreter`, `pomodoro` (MP) | 5 minuteurs, persistants : ils sonnent même après un redémarrage, par MP (ou dans le salon avec `ici`), avec les boutons Pause, +5 min et Arrêter, réservés à leur propriétaire |
| `/remind creer texte [dans] [quand] [ici]`, `liste`, `supprimer` (MP) | rappels datés (`dans: 1h30`, `quand: demain 9h`, `tomorrow 9am`, `18h30`) dans votre fuseau |
| `/time horloge [lieux]`, `horodatage`, `fuseau` (MP) | heure de plusieurs villes (`Kolkata`, `UTC+2` compris), horodatage `<t:…>`, votre fuseau personnel |
| `/calc expression`, `/convert valeur de vers` (MP) | calculatrice sans `eval` (séparateurs `1 000` et `2,5`, `×`, `÷`) ; unités, devises (taux fixes de l’euro ou vos taux) et fuseaux |
| `/rate definir de vers taux`, `liste`, `effacer` (MP) | vos taux de change, liés à votre compte |

Rubrique **Absences et activité** de `/config voir` : avis d’absence (et leur durée), statistiques, rappels et minuteurs dans les salons. `/config diagnostic` signale un serveur où Nex ne peut pas écrire, une IA inutilisable, une base des fuseaux absente (paquet `tzdata`) ou un Nex qui n’est pas le bot officiel. `/fun de formule:2d6+3`, `/fun piece nombre:10` et `/fun equipes` lancent des dés à formule, plusieurs pièces et forment des équipes.

### IA externe pour `/ask` (option de l’administrateur, J51e-2)

Par défaut, rien ne change : `/ask` n’appelle que l’IA de l’instance, à une adresse locale ou privée, et sans elle Nex l’explique. Si le moteur de l’instance transmet lui-même à un service extérieur, `/ask` et `/recap ia` répondent « en pause » tant que l’administrateur ne l’a pas accepté dans le Panneau Admin (J65b) ; ensuite, le pied de la réponse dit que le texte a quitté l’instance. La personne qui héberge Nex peut autoriser **un** fournisseur externe compatible OpenAI (`POST …/v1/chat/completions`) par trois réglages de l’environnement de Nex, donnés ensemble :

| Variable | Rôle |
|---|---|
| `NEX_AI_EXTERNAL_URL` | adresse du point d’accès, `https://` seulement, sans identifiants, sans `?` ni `#`, vers un hôte public ; sans chemin, Nex ajoute `/v1/chat/completions` |
| `NEX_AI_EXTERNAL_MODEL` | nom du modèle chez ce fournisseur, 64 caractères au plus |
| `NEX_AI_EXTERNAL_KEY` ou `NEX_AI_EXTERNAL_KEY_FILE` | la clé (8 à 512 caractères), ou le chemin d’un fichier qui ne contient qu’elle |

Exemples d’adresses : `https://api.openai.com/v1/chat/completions`, `https://api.mistral.ai/v1/chat/completions`, `https://api.anthropic.com/v1/chat/completions` (la couche de compatibilité OpenAI d’Anthropic), ou tout service qui parle ce format. Donnez l’adresse entière : seule une adresse sans chemin reçoit `/v1/chat/completions` ; une adresse qui s’arrête à `/v1` est appelée telle quelle et échoue.

- **Où les poser** : dans `/etc/nex-rcord/nex.env` sur le Pi ; ailleurs, dans `bots/nex-rcord/.env` ou dans l’environnement de `rcord-server`, qui transmet à Nex toutes les variables `NEX_*` sauf `NEX_TOKEN`. Redémarrez Nex ensuite. Un réglage incomplet ou refusé arrête Nex au démarrage (code 2) avec un message qui ne contient jamais la clé.
- **Ce qui part** : la question de `/ask` (1 000 caractères au plus) et la consigne de Nex, rien d’autre : ni pseudo, ni identifiant, ni historique. La réponse porte le pied « Réponse d’une IA externe (hôte), choisie par l’administrateur : votre question a quitté l’instance. » `/recap ia` reste sur l’IA de l’instance : les messages d’un salon ne partent jamais chez ce fournisseur.
- **Garde-fous** : `https://` avec certificat vérifié, sans exception ; seule l’adresse réglée est appelée, jamais une adresse écrite par un membre ; le nom est résolu et toutes ses adresses doivent être publiques (une adresse privée, locale, link-local ou de métadonnées comme `169.254.169.254` fait refuser l’appel), puis la connexion vise l’adresse vérifiée ; aucune redirection n’est suivie ; 30 s au plus pour tout l’échange et 64 Kio de réponse au plus. La clé ne voyage que dans l’en-tête `Authorization: Bearer` : elle n’est dans aucun argument, aucun journal, aucun message d’erreur, et `/config diagnostic` ne nomme que l’hôte et le modèle.
- **Bot officiel seulement** : un Nex lancé à part, avec son propre jeton, refuse d’appeler le fournisseur.
- **Corps envoyé** : `model`, `messages`, `max_tokens` (700) et `stream: false`, sans température. Un modèle qui refuse `max_tokens`, ou qui dépense ce budget en raisonnement avant de répondre, donnera une erreur ou une réponse vide : préférez un modèle de conversation courant. L’option n’a jamais été essayée contre un vrai fournisseur (tests contre un faux serveur local seulement).
- **Anthropic** : sa documentation présente cette couche de compatibilité comme un moyen de tester et de comparer, pas comme une solution de production. Une clé rattachée à toute l’organisation y exige un en-tête `anthropic-workspace-id` que Nex n’envoie pas : prenez une clé d’un espace de travail. Les modèles Claude récents raisonnent par défaut, ce qui entame les 700 jetons de la réponse.
- **Sous systemd, clé hors de `nex.env`** : `sudo systemctl edit nex-rcord`, puis les deux lignes ci-dessous, avec `/etc/nex-rcord/ia.cle` en `0600 root` ; systemd lit le fichier et ne l’expose qu’au service.

```ini
[Service]
LoadCredential=nex-ai-key:/etc/nex-rcord/ia.cle
Environment=NEX_AI_EXTERNAL_KEY_FILE=%d/nex-ai-key
```

## Hébergement (`/owner`)

Les commandes `/owner` sont réservées aux identifiants listés dans `NEX_OWNER_IDS` ; si la variable est vide ou absente, tout le monde est refusé. Les réponses sont éphémères.

| Commande | Effet |
|---|---|
| `/owner sync` | republie la liste des commandes slash auprès de rcord |
| `/owner reload <module>` | recharge un module de Nex à chaud, sans doublon de commande, de tâche ni de gestionnaire ; en cas d’erreur, l’ancienne version reste en place |
| `/owner backup` | sauvegarde à chaud tout de suite, vérifie son intégrité et applique la rotation |
| `/owner botstats` | latence, durée de fonctionnement, serveurs, membres, taille et version de la base, dernière sauvegarde |

## Modération

| Commande | Permission |
|---|---|
| `/mod warn membre1:@a [membre2:@b … membre5:@e] [raison]` | Exclure temporairement |
| `/mod unwarn <cas> [raison]` | Exclure temporairement |
| `/mod clearwarns <membre> [raison]` | Exclure temporairement |
| `/mod note <membre> <texte>` | Exclure temporairement |
| `/mod timeout <membre> [durée] [raison]` | Exclure temporairement |
| `/mod untimeout <membre> [raison]` | Exclure temporairement |
| `/mod kick <membre> [raison]` | Expulser des membres |
| `/mod ban <membre> [durée] [raison] [supprimer_messages]` | Bannir des membres |
| `/mod unban <membre> [raison]` | Bannir des membres |
| `/mod softban <membre> [raison] [supprimer_messages]` | Bannir des membres |
| `/mod case <numéro>` | Exclure temporairement |
| `/mod history [membre] [page]` | libre pour soi ; Exclure temporairement pour un tiers |
| `/mod clear <nombre> [membre] [type] [contient]` | Gérer les messages |
| `/mod lock [salon] [raison]` / `unlock` | Gérer les salons |
| `/mod slowmode <durée> [salon] [raison]` | Gérer les salons |

Repères :

- **Durées** : `10m`, `2h`, `7d`, mais aussi `10s`, `1h30`, `2j` ou `1sem`. L’exclusion temporaire va de 10 secondes à 28 jours, 1 heure par défaut. Le bannissement temporaire va d’une minute à un an.
- **Plusieurs membres** : `/mod warn` avertit jusqu’à cinq membres d’un coup avec la même raison ; la réponse liste ceux qui n’ont pas pu l’être, avec la cause. Chaque membre averti reçoit un message privé (comme pour les autres sanctions), et la carte dit s’il n’a pas pu être joint.
- **Nettoyage** : `/mod clear` supprime jusqu’à 500 messages, cherchés dans les 2 000 derniers ; `type` ne vise que les messages des robots, des humains, ceux qui portent un lien ou un fichier, `contient` ceux qui portent un texte. Les messages épinglés ne sont jamais supprimés, et la réponse dit combien ont été gardés.
- **Cas** : chaque sanction ouvre un cas numéroté par serveur ; un numéro n’est jamais réutilisé. La réponse à une sanction est la carte du cas, avec **Voir le cas**. `/mod case` affiche la fiche avec **Modifier la raison**, **Voir le casier** et **Supprimer** ; la suppression demande une confirmation dans le même message, et **Annuler** ramène à la fiche. Le casier (`/mod history`) montre 5 cas par page, avec **Précédent**, le numéro de page, **Suivant** et un menu pour ouvrir un cas. `clearwarns` désactive les avertissements sans effacer l’historique. Une note n’est jamais envoyée au membre.
- **Bannissement temporaire** : la levée survit à un redémarrage de Nex et ouvre un cas `unban`.
- **Purge au bannissement** : `supprimer_messages` vaut `aucune`, `1h`, `6h`, `12h`, `24h`, `3j` ou `7j`. Par défaut, `aucune` pour `ban` et `24h` pour `softban`. Seuls les messages de la période sont supprimés, les plus anciens restent. La réponse au bannissement et le journal d’audit de rcord donnent la période.
- **Raisons** : elles figurent dans le journal d’audit de rcord.
- **Paliers** : le modérateur doit détenir la permission de la sanction déclenchée. Le cas automatique a Nex pour auteur.
- **Verrouillage** : rcord exige « Envoyer des messages » pour lancer une commande slash dans un salon. Dans un salon verrouillé, un modérateur sans cette permission lance donc `/mod unlock salon:#salon` depuis un autre salon, par exemple celui du staff.

### Centre d’aide

`/help` ouvre, en message éphémère, la liste des catégories (Général, Jeux, Modération, Sécurité, Accueil et rôles, Niveaux, Économie, Casino, Musique, Tickets, Communauté, Configuration, Menus contextuels, Hébergement) avec leur nombre de commandes et la commande principale. Un menu ouvre une catégorie (10 commandes par page), puis la fiche d’une commande : syntaxe slash, exemple, options, alias, permission requise, délai entre deux utilisations et votre accès. Les commandes que vos permissions ne permettent pas d’utiliser portent 🔒. `/help recherche:` propose les commandes au fil de la frappe ; **Rechercher** ouvre une fenêtre. La recherche ignore les accents et la casse, et trouve une commande par son nom, son chemin slash (`/casino blackjack`) ou un alias courant (`bj`, `np`, `rank`, `setup`…). La liste est construite à partir des commandes enregistrées : une commande ajoutée y apparaît d’elle-même.

### Panneaux

Les panneaux de Nex (aide, configuration, fiche de cas, casier) sont éphémères : seule la personne qui a lancé la commande les voit et peut s’en servir. Chaque bouton ou menu met à jour le même message. Un panneau reste actif 15 minutes ; au-delà, un clic répond « Ce panneau a expiré » et invite à relancer la commande.

### Menus contextuels

- Sur un membre :
  - **Infos membre** ;
  - **Casier** ;
  - **Warn rapide** : fenêtre de raison, puis le même avertissement que `/mod warn`.
- Sur un message :
  - **Signaler au staff** : fenêtre de raison, puis un signalement dans le salon du journal ;
  - **Infos / Traduire message** : informations, plus la traduction si un fournisseur est choisi ;
  - **Fond de carte XP** : sur votre propre message, prend son image comme fond de votre carte de rang, après un aperçu.

## Traduction et vie privée

La traduction est désactivée tant qu’un administrateur ne choisit pas un fournisseur avec `/config traduction`. Le message de confirmation le rappelle : **le texte traduit est envoyé au service choisi**.

- **DeepL** : clé `NEX_DEEPL_KEY` (une clé gratuite finit par `:fx`).
- **LibreTranslate** : votre serveur, `NEX_LIBRETRANSLATE_URL` (https, ou http sur la même machine) et `NEX_LIBRETRANSLATE_KEY` si besoin.

Nex ne traduit jamais un message chiffré d’une conversation secrète. Si le service ne répond pas, il affiche « Traduction momentanément indisponible ».

## Données, sauvegardes et journal

- **Base** : `data/nex.db` (SQLite en WAL), migrée automatiquement ; une copie est faite avant chaque migration.
- **Sauvegardes** : une sauvegarde à chaud vérifiée est écrite dans `data/backups/` toutes les `NEX_BACKUP_HOURS` heures (24 par défaut). Les sauvegardes de plus de 7 jours sont supprimées, sauf la plus récente.
- **Départ d’un serveur** : quand Nex quitte un serveur, ses données sont gardées 30 jours puis effacées. `/config effacer-donnees` les efface tout de suite.
- **Journal** : `logs/nex.log`, 5 Mo × 5 fichiers. Jeton et clés n’y apparaissent jamais.
- **Absences et activité** : absences, statistiques (35 jours), minuteurs, rappels, fuseaux et taux de change (migration v9). `/config effacer-donnees` et la purge à 30 jours d’un serveur quitté les effacent pour le serveur ; `/stats effacer` efface celles d’une personne.

## Reprendre les données d’Echo (`migrate-echo`)

```
python -m nex_rcord migrate-echo --source /var/lib/rcord/backups/pre-migration-0049-to-0050-<horodatage>.db [--data-dir /var/lib/nex-rcord]
```

Depuis J51d-2, la migration `0050` de rcord supprime les tables d’Echo : la source est une copie prise **avant** la mise à jour, soit la copie automatique que `rcord-server` écrit dans `backups/` avant d’appliquer la migration, soit une sauvegarde `rcord-cli admin backup` faite avec le binaire encore installé (tout nouveau `rcord-cli` migre la base avant de la sauvegarder). Une base déjà migrée est refusée (code 2) avec un message qui le dit. Procédure complète : `docs/guide-admin.md`, section 19.

La commande ouvre la copie en lecture seule, sauvegarde `nex.db`, puis copie les absences en cours avec leurs mentions de salon et le temps vocal par jour des 35 derniers jours. Chaque ligne copiée est notée : une seconde exécution ne copie rien. Une absence déjà ouverte dans Nex et un jour déjà compté par Nex sont gardés tels quels. Le rapport, en français, dit ce qui a été copié et ce qui ne l’est pas : minuteurs et taux saisis dans Echo (gardés par le navigateur de chaque appareil), nombre de messages (Nex compte depuis son arrivée), réglages de l’IA (Nex les lit dans l’instance). Codes de sortie : 0 fait, 2 source refusée, 3 `nex.db` impossible à écrire.

Sous systemd, l’utilisateur `nex` ne peut pas lire `/var/lib/rcord` (`0700`, propriété de `rcord`) : passez par une copie confiée à `nex` le temps de l’import, puis supprimée, car elle contient les empreintes des sessions et des jetons. La sauvegarde se prend **avant** `deploy-pi.sh`, avec le `rcord-cli` encore installé :

```bash
sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin backup'
sudo install -m 600 -o nex -g nex /var/lib/rcord/backups/rcord-<horodatage>/rcord.db /var/lib/nex-rcord/echo-source.db
sudo systemctl stop nex-rcord
sudo runuser -u nex -- bash -c 'cd /opt/nex-rcord && venv/bin/python -m nex_rcord migrate-echo --source /var/lib/nex-rcord/echo-source.db --data-dir /var/lib/nex-rcord'
sudo rm /var/lib/nex-rcord/echo-source.db
sudo systemctl start nex-rcord
```

La première commande affiche le dossier de la sauvegarde (`/var/lib/rcord/backups/rcord-<horodatage>`). Les autres se lancent après la mise à jour. Sans cette sauvegarde, prenez la copie automatique `/var/lib/rcord/backups/pre-migration-0049-to-0050-<horodatage>.db` comme source de `install`.

## Codes de sortie

| Code | Sens |
|---|---|
| 0 | arrêt demandé (Ctrl+C, SIGTERM) |
| 1 | erreur fatale (jeton refusé, instance injoignable de façon définitive) |
| 2 | configuration invalide (`NEX_TOKEN` absent, URL refusée, `.env` mal formé) |
| 3 | une autre copie tourne déjà (même dossier de données ou même jeton) |

`python -m nex_rcord doctor` ne lance pas Nex : il sort avec 0 quand `yt-dlp`, `Pillow` et `tzdata` sont là, 1 s’il en manque un, 2 si le `.env` est mal formé.

L’unité systemd ne relance pas Nex après le code 2. Après le code 3, elle réessaie toutes les 30 secondes : après une coupure de courant, la session d’avant reste ouverte jusqu’à 90 secondes côté rcord. Elle abandonne après cinq échecs en cinq minutes, le cas d’une vraie seconde copie.

## Tests

```
cd bots/nex-rcord
PYTHONPATH=../../sdk/python python -m unittest discover -s tests -t .
npx --yes pyright@1.1.408
npx --yes pyright@1.1.414
```

Les tests en conditions réelles lancent un vrai `rcord-server` éphémère : `tests/test_live.py` (modération, Nex comme processus séparé), `tests/test_live_security.py` (AutoMod, captcha image et défi sans image, carte de bienvenue, règlement, panneau de rôles, anti-raid déclenché puis levé, bannissement avec purge, Nex dans le même processus), `tests/test_live_levels.py` (niveaux, carte de rang, fonds, classements), `tests/test_live_economy.py` (quotidien, travail, boutique et rôle temporaire, achat en bourse et graphique PNG, blackjack, duel de pile ou face) `tests/test_live_tickets.py` (panneau, formulaire, salon privé, prise en charge, transcript HTML téléchargé, message privé) , `tests/test_live_community.py` (rubriques de `/config voir`, giveaway tiré, liste d’attente et MP de promotion, statut de suggestion et MP, vocal temporaire verrouillé, masqué puis réaffiché, qui survit à un redémarrage puis disparaît, anniversaire annoncé au redémarrage avec son rôle) `tests/test_live_official.py` (bot officiel : `/calc`, minuteur en MP mis à jour sur place puis sonnerie, `/ask` sans IA, absence et mentions dans un serveur, `migrate-echo` refusé sur la base en service, déjà migrée (`PUT /users/@me/afk` y répond 404), puis `rcord-server` qui lance et arrête Nex lui-même) et `tests/test_live_tools.py` (sondage voté, commande personnalisée par `/perso` et par déclencheur, recherche dans `/help`, `/ping`, `/profil`, `/owner botstats`, salon de statistiques, thème déployé, assistant de démarrage, sonde `/health` ouverte puis fermée). Ils ne s’exécutent que si `target/debug/rcord-server` existe (`cargo build -p rcord-server`) ou si `RCORD_SERVER_BIN` désigne un binaire. `tests/test_live_music.py` (radio sur deux serveurs à la fois, cadence mesurée au SFU, `skip`, `leave`, avec et sans ffmpeg) demande aussi `target/debug/rcord-voice` (`RCORD_VOICE_BIN`).
