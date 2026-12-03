# Nex pour rcord

Nex est le robot communautaire francophone des serveurs rcord : modération avec casier, journal du staff, menus contextuels et cartes PNG. Il est écrit en Python avec le SDK `rcord_bot` de ce dépôt et la bibliothèque standard, sans autre dépendance.

Cette version (J51a-1, présentation refaite en J51a-ui) livre le socle, le moteur PNG, la modération, le centre d’aide `/help` et le panneau de configuration. Nex ne répond qu’aux commandes slash. La sécurité (AutoMod, anti-raid, anti-nuke, captcha), l’accueil et les panneaux de rôles arrivent avec J51a-2 ; l’XP avec J51b ; les commandes personnalisées avec J51c.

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
   - **Contenu des messages** : Nex l’utilise pour joindre un extrait du message signalé avec **Signaler au staff**. Sans lui, le signalement arrive sans extrait, et Nex l’écrit dans son journal au démarrage.

   Pourquoi garder **Contenu des messages** alors que toutes les commandes de Nex sont des commandes slash : rcord masque le texte des messages lus par un robot qui n’a pas cet intent, et le signalement au staff lit le message visé. L’AutoMod (J51a-2), l’XP (J51b) et les commandes personnalisées (J51c) passeront aussi par la chaîne `on_message`, qui reste en place sans étape de commande. **Messages** reste nécessaire pour recevoir ces messages, **Membres** pour la hiérarchie et les rôles.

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
| `/config voir` | panneau de configuration éphémère : l’état de chaque réglage, modifiable sur place |
| `/config logs [salon]` | salon du journal du staff (sans salon : désactivé) |
| `/config langue fr\|en` | langue du serveur (journal, messages publics) |
| `/config traduction aucun\|deepl\|libretranslate` | fournisseur de traduction, désactivé par défaut |
| `/config moderation paliers <valeur>` | sanctions automatiques, par exemple `3:timeout:1h, 5:kick, 7:ban` |
| `/config moderation expiration <jours>` | expiration des avertissements (`0` = jamais) |
| `/config moderation mp <oui\|non>` | message privé avant exclusion, bannissement, softban et exclusion temporaire |
| `/config moderation modele <texte>` | modèle de ce message ; variables `{serveur}`, `{action}`, `{raison}`, `{duree}`, `{moderateur}`, `{membre}` ; `defaut` pour revenir au texte d’origine. Sans modèle, le message donne le serveur, la sanction, la raison et la durée, sans nommer le modérateur |
| `/config moderation role-ajouter\|role-retirer <rôle>` | rôles modérateurs : ils ouvrent les commandes de modération, jamais `/config` |
| `/config diagnostic` | vérifie les intents et les permissions de Nex, module par module |
| `/config effacer-donnees` | propriétaire du serveur seulement, confirmation en deux étapes |

Le panneau `/config voir` s’ouvre sur un résumé et un menu de rubriques : **Journaux** (choix du salon textuel, ou désactivation), **Langue**, **Sanctions** (paliers, expiration et modèle par des fenêtres, message privé par un bouton), **Rôles modérateurs** (menu de rôles, 10 au plus), **Traduction**, **Diagnostic** et **Données** (effacement en deux étapes, propriétaire seulement). Chaque changement met à jour le panneau sans nouveau message ; les sous-commandes restent disponibles pour aller vite.

Chaque membre choisit sa langue avec `/langue fr|en|reset`. Sans choix, il reçoit la langue du serveur ; sans réglage, le français.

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
| `/mod ban <membre> [durée] [raison]` | Bannir des membres |
| `/mod unban <membre> [raison]` | Bannir des membres |
| `/mod softban <membre> [raison]` | Bannir des membres |
| `/mod case <numéro>` | Exclure temporairement |
| `/mod history [membre] [page]` | libre pour soi ; Exclure temporairement pour un tiers |
| `/mod clear <nombre> [membre]` | Gérer les messages |
| `/mod lock [salon] [raison]` / `unlock` | Gérer les salons |
| `/mod slowmode <durée> [salon] [raison]` | Gérer les salons |

Repères :

- **Durées** : `10m`, `2h`, `7d`, mais aussi `10s`, `1h30`, `2j` ou `1sem`. L’exclusion temporaire va de 10 secondes à 28 jours, 1 heure par défaut. Le bannissement temporaire va d’une minute à un an.
- **Plusieurs membres** : `/mod warn` avertit jusqu’à cinq membres d’un coup avec la même raison ; la réponse liste ceux qui n’ont pas pu l’être, avec la cause.
- **Cas** : chaque sanction ouvre un cas numéroté par serveur ; un numéro n’est jamais réutilisé. La réponse à une sanction est la carte du cas, avec **Voir le cas**. `/mod case` affiche la fiche avec **Modifier la raison**, **Voir le casier** et **Supprimer** ; la suppression demande une confirmation dans le même message, et **Annuler** ramène à la fiche. Le casier (`/mod history`) montre 5 cas par page, avec **Précédent**, le numéro de page, **Suivant** et un menu pour ouvrir un cas. `clearwarns` désactive les avertissements sans effacer l’historique. Une note n’est jamais envoyée au membre.
- **Bannissement temporaire** : la levée survit à un redémarrage de Nex et ouvre un cas `unban`.
- **Raisons** : elles figurent dans le journal d’audit de rcord.
- **Paliers** : le modérateur doit détenir la permission de la sanction déclenchée. Le cas automatique a Nex pour auteur.
- **Verrouillage** : rcord exige « Envoyer des messages » pour lancer une commande slash dans un salon. Dans un salon verrouillé, un modérateur sans cette permission lance donc `/mod unlock salon:#salon` depuis un autre salon, par exemple celui du staff.

### Centre d’aide

`/help` ouvre, en message éphémère, la liste des catégories (Général, Modération, Configuration, Menus contextuels) avec leur nombre de commandes et la commande principale. Un menu ouvre une catégorie (10 commandes par page), puis la fiche d’une commande : syntaxe slash, exemple, options, permission requise, délai entre deux utilisations et votre accès. Les commandes que vos permissions ne permettent pas d’utiliser portent 🔒. **Rechercher** ouvre une fenêtre ; la recherche ignore les accents et la casse. La liste est construite à partir des commandes enregistrées : une commande ajoutée y apparaît d’elle-même.

### Panneaux

Les panneaux de Nex (aide, configuration, fiche de cas, casier) sont éphémères : seule la personne qui a lancé la commande les voit et peut s’en servir. Chaque bouton ou menu met à jour le même message. Un panneau reste actif 15 minutes ; au-delà, un clic répond « Ce panneau a expiré » et invite à relancer la commande.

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
