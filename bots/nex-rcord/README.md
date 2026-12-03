# Nex pour rcord

Nex est le robot communautaire francophone des serveurs rcord : modération avec casier, journal du staff, menus contextuels et cartes PNG. Il est écrit en Python avec le SDK `rcord_bot` de ce dépôt et la bibliothèque standard, sans autre dépendance.

Cette version (J51a-1) livre le socle, le moteur PNG et la modération. La sécurité (AutoMod, anti-raid, anti-nuke, captcha), l’accueil et les panneaux de rôles arrivent avec J51a-2 ; l’XP avec J51b ; les commandes personnalisées avec J51c.

## Prérequis

- Python 3.11 ou plus récent : le SDK `rcord_bot` 0.3 l’exige. Raspberry Pi OS Bookworm fournit Python 3.11.
- Le SDK du dépôt (`sdk/python`), installé dans l’environnement de Nex.
- Pillow, facultatif : s’il est installé (`python -m pip install pillow`), Nex l’utilise pour dessiner les cartes, avec le même rendu. Sans lui, le moteur en Python pur suffit.
- Une instance rcord J50b ou plus récente.

## 1. Créer l’application et son robot

1. Dans rcord, ouvrez **Paramètres utilisateur › Portail Développeur**, onglet **Applications et robots**.
2. Saisissez un nom (« Nex ») dans **Nom de la nouvelle application** et validez.
3. Onglet **Robot** : copiez le jeton. Il n’est affiché qu’une fois ; s’il fuit, utilisez **Réinitialiser le jeton**.
4. Toujours dans **Robot**, section **Intents du gateway**, cochez :
   - **Serveurs** ;
   - **Membres** : arrivées, départs et rôles, nécessaires à la hiérarchie ;
   - **Messages** ;
   - **Contenu des messages** : sans lui, les commandes à préfixe (`%warn`…) restent muettes, et Nex l’écrit dans son journal au démarrage.

## 2. Inviter Nex sur un serveur

1. Onglet **Installation** du Portail Développeur : cochez ces permissions.

   | Permission | Utilisée par |
   |---|---|
   | Voir les salons | tout |
   | Envoyer des messages | tout |
   | Joindre des fichiers | cartes PNG |
   | Gérer les messages | `clear` |
   | Gérer les salons | `slowmode` |
   | Gérer les permissions | `lock`, `unlock` |
   | Expulser des membres | `kick` |
   | Bannir des membres | `ban`, `unban`, `softban` |
   | Exclure temporairement | `timeout`, `untimeout`, paliers |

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

## 4. Lancer Nex sur un Raspberry Pi (systemd)

Depuis la racine du dépôt, sur le Pi :

```sh
sudo useradd --system --home-dir /opt/nex-rcord --shell /usr/sbin/nologin nex
sudo mkdir -p /opt/nex-rcord /etc/nex-rcord
sudo cp -r bots/nex-rcord/nex_rcord /opt/nex-rcord/
sudo python3 -m venv /opt/nex-rcord/venv
sudo /opt/nex-rcord/venv/bin/python -m pip install ./sdk/python
sudo install -m 600 -o root -g root bots/nex-rcord/.env.example /etc/nex-rcord/nex.env
sudo nano /etc/nex-rcord/nex.env
sudo cp bots/nex-rcord/deploy/nex-rcord.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now nex-rcord
journalctl -u nex-rcord -f
```

L’unité range les données dans `/var/lib/nex-rcord` et le journal dans `/var/log/nex-rcord`. Laissez donc `NEX_DATA_DIR` et `NEX_LOG_DIR` commentés dans `/etc/nex-rcord/nex.env`. `systemctl stop nex-rcord` envoie SIGTERM, que Nex traite comme Ctrl+C.

Si Nex s’arrête avec le code 3 parce qu’une autre copie tourne vraiment, l’unité abandonne après cinq essais (environ deux minutes et demie) ; arrêtez l’autre copie, puis `sudo systemctl reset-failed nex-rcord` et `sudo systemctl start nex-rcord`.

Pour mettre Nex à jour, recopiez `nex_rcord` (et le SDK s’il a changé), puis `sudo systemctl restart nex-rcord`.

## Qui lance Nex ?

**Un seul Nex par instance rcord.** En général, l’administrateur de l’instance crée l’application, garde le jeton et fait tourner Nex sur la machine du serveur rcord ou sur un Pi voisin. Les propriétaires de serveurs ne lancent rien : ils invitent Nex avec le lien d’installation, puis le règlent avec `/config`.

Deux garde-fous empêchent qu’un même Nex tourne deux fois :

- **Même dossier de données** : un verrou exclusif (`nex.lock`) refuse le second lancement. Celui-ci s’arrête avec le code 3 et le message « Nex est déjà lancé sur cette machine… ».
- **Même jeton ailleurs** : au démarrage, rcord indique combien de sessions ce robot a ouvertes. Si une autre copie est déjà connectée, la nouvelle s’arrête aussitôt, avant de traiter le moindre message, avec le code 3 et le message « Une autre copie de Nex tourne déjà avec ce jeton… ». Aucun message n’est donc traité deux fois. Au-delà de deux sessions, rcord refuse la connexion (code 4014) et Nex s’arrête de la même façon.

Après une coupure réseau brutale, rcord garde l’ancienne session environ deux minutes (90 s sans battement de cœur) avant de la fermer : attendez ce délai avant de relancer Nex ailleurs. Quelqu’un qui veut son propre robot crée sa propre application ; il obtient un autre jeton et une copie indépendante, avec ses propres données.

## Configuration (`/config`, permission « Gérer le serveur »)

| Commande | Effet |
|---|---|
| `/config voir` | réglages du serveur, en message éphémère |
| `/config logs [salon]` | salon du journal du staff (sans salon : désactivé) |
| `/config prefixe <valeur>` | préfixe des commandes, `%` par défaut, 5 caractères au plus |
| `/config langue fr\|en` | langue du serveur (journal, messages publics) |
| `/config traduction aucun\|deepl\|libretranslate` | fournisseur de traduction, désactivé par défaut |
| `/config moderation paliers <valeur>` | sanctions automatiques, par exemple `3:timeout:1h, 5:kick, 7:ban` |
| `/config moderation expiration <jours>` | expiration des avertissements (`0` = jamais) |
| `/config moderation mp <oui\|non>` | message privé avant exclusion, bannissement, softban et exclusion temporaire |
| `/config moderation modele <texte>` | modèle de ce message ; variables `{serveur}`, `{action}`, `{raison}`, `{duree}` ; `defaut` pour revenir au texte d’origine |
| `/config moderation role-ajouter\|role-retirer <rôle>` | rôles modérateurs : ils ouvrent les commandes de modération, jamais `/config` |
| `/config diagnostic` | vérifie les intents et les permissions de Nex, module par module |
| `/config effacer-donnees` | propriétaire du serveur seulement, confirmation en deux étapes |

Chaque membre choisit sa langue avec `/langue fr|en|reset`. Sans choix, il reçoit la langue du serveur ; sans réglage, le français.

## Modération

Chaque commande existe en commande slash (`/mod …`) et avec le préfixe du serveur (`%warn …`).

| Commande | Alias à préfixe | Permission |
|---|---|---|
| `/mod warn <membres> [raison]` | `%warn @a @b raison` | Exclure temporairement |
| `/mod unwarn <cas> [raison]` | `%unwarn` | Exclure temporairement |
| `/mod clearwarns <membre> [raison]` | `%clearwarns` | Exclure temporairement |
| `/mod note <membre> <texte>` | `%note` | Exclure temporairement |
| `/mod timeout <membre> [durée] [raison]` | `%timeout`, `%mute` | Exclure temporairement |
| `/mod untimeout <membre> [raison]` | `%untimeout`, `%unmute` | Exclure temporairement |
| `/mod kick <membre> [raison]` | `%kick` | Expulser des membres |
| `/mod ban <membre> [durée] [raison]` | `%ban @x 7d raison` | Bannir des membres |
| `/mod unban <membre> [raison]` | `%unban` | Bannir des membres |
| `/mod softban <membre> [raison]` | `%softban` | Bannir des membres |
| `/mod case <numéro>` | `%case`, `%cas` | Exclure temporairement |
| `/mod history [membre] [page]` | `%history`, `%casier`, `%warns` | libre pour soi ; Exclure temporairement pour un tiers |
| `/mod clear <nombre> [membre]` | `%clear` | Gérer les messages |
| `/mod lock [salon] [raison]` / `unlock` | `%lock`, `%unlock` | Gérer les salons |
| `/mod slowmode <durée> [salon] [raison]` | `%slowmode` | Gérer les salons |

Repères :

- **Durées** : `10s`, `5m`, `1h30`, `2j` (ou `2d`), `1sem`. L’exclusion temporaire va de 10 secondes à 28 jours, 1 heure par défaut. Le bannissement temporaire va d’une minute à un an. Avec le préfixe, la durée se place juste après les membres et avant la raison.
- **Cas** : chaque sanction ouvre un cas numéroté par serveur ; un numéro n’est jamais réutilisé. `/mod case` affiche le cas avec les boutons **Modifier la raison** et **Supprimer** (avec confirmation). `clearwarns` désactive les avertissements sans effacer l’historique. Une note n’est jamais envoyée au membre.
- **Bannissement temporaire** : la levée survit à un redémarrage de Nex et ouvre un cas `unban`.
- **Raisons** : elles figurent dans le journal d’audit de rcord.
- **Paliers** : le modérateur doit détenir la permission de la sanction déclenchée. Le cas automatique a Nex pour auteur.
- **Verrouillage** : rcord exige « Envoyer des messages » pour lancer une commande slash dans un salon. Dans un salon verrouillé, un modérateur sans cette permission lance donc `/mod unlock salon:#salon` depuis un autre salon, par exemple celui du staff.

### Menus contextuels

- Sur un membre :
  - **Infos membre** ;
  - **Casier** ;
  - **Warn rapide** : fenêtre de raison, puis le même avertissement que `/mod warn`.
- Sur un message :
  - **Signaler au staff** : fenêtre de raison, puis un signalement dans le salon du journal ;
  - **Infos / Traduire message** : informations, plus la traduction si un fournisseur est choisi.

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

## Codes de sortie

| Code | Sens |
|---|---|
| 0 | arrêt demandé (Ctrl+C, SIGTERM) |
| 1 | erreur fatale (jeton refusé, instance injoignable de façon définitive) |
| 2 | configuration invalide (`NEX_TOKEN` absent, URL refusée, `.env` mal formé) |
| 3 | une autre copie tourne déjà (même dossier de données ou même jeton) |

L’unité systemd ne relance pas Nex après le code 2. Après le code 3, elle réessaie toutes les 30 secondes : après une coupure de courant, la session d’avant reste ouverte jusqu’à 90 secondes côté rcord. Elle abandonne après cinq échecs en cinq minutes, le cas d’une vraie seconde copie.

## Tests

```
cd bots/nex-rcord
PYTHONPATH=../../sdk/python python -m unittest discover -s tests -t .
npx --yes pyright@1.1.408
```

Le test en conditions réelles (`tests/test_live.py`) lance un vrai `rcord-server` éphémère, puis Nex comme processus séparé. Il ne s’exécute que si `target/debug/rcord-server` existe (`cargo build -p rcord-server`) ou si `RCORD_SERVER_BIN` désigne un binaire.
