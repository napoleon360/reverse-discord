---
title: Sauvegardes, restauration et mises à jour
nav: Sauvegardes et mises à jour
group: exploitation
order: 2
summary: rcord-cli admin backup, le minuteur quotidien, la restauration serveur arrêté et ce qu’une mise à jour migre.
---

Toute l’instance tient dans une base SQLite en mode WAL et un dossier de fichiers. La sauvegarde en fait une copie cohérente, serveur en marche.

## Prérequis

- Une base sur fichier (`DATABASE_URL` en `sqlite:///…`) : une base en mémoire ne se sauvegarde pas.
- L’environnement de rcord chargé avant chaque commande `rcord-cli`.
- Vos secrets gardés à part, hors de la machine : `RCORD_TOTP_SECRET` et `RCORD_OAUTH_ENC_KEY` ne sont jamais copiés dans une sauvegarde.

## Étapes

### Sauvegarder

```bash
sudo bash -c 'set -a; . /etc/rcord/rcord.env; set +a; runuser -u rcord -- /opt/rcord/rcord-cli admin backup'
```

La commande écrit un dossier `<RCORD_DATA_DIR>/backups/rcord-<AAAAMMJJ-HHMMSSmmm>/` qui contient :

| Fichier | Contenu |
| --- | --- |
| `rcord.db` | Copie cohérente de la base par `VACUUM INTO` |
| `files.tar` | Pièces jointes et avatars |
| `manifest.json` | Date, version du schéma, nombre de fichiers |

Le bouton « Créer une sauvegarde » du Panneau Admin fait la même chose.

### Automatiser

Sous systemd, `rcord-backup.timer` lance chaque jour à 3 h 30 `/opt/rcord/backup.sh`, qui appelle `rcord-cli admin backup`, vérifie le dossier produit et garde les sept plus récents.

```bash
systemctl list-timers rcord-backup.timer
sudo systemctl start rcord-backup.service
```

Deux variables règlent le script :

| Variable | Défaut | Effet |
| --- | --- | --- |
| `RCORD_BACKUP_KEEP` | 7 | Nombre de sauvegardes gardées. |
| `RCORD_BACKUP_COPY_TO` | vide | Dossier où recopier chaque sauvegarde (un `cp` local). |

> [!WARNING] Sortez les sauvegardes de la machine
> Une sauvegarde sur la même carte SD ou le même disque ne protège pas d’une panne. Pointez `RCORD_BACKUP_COPY_TO` vers un disque externe ou un partage monté, ou copiez les dossiers ailleurs.

### Restaurer

Le serveur doit être arrêté. La restauration remplace la base et les fichiers, et refuse une sauvegarde d’un schéma plus récent que le binaire.

```bash
sudo /opt/rcord/restore.sh /var/lib/rcord/backups/rcord-<horodatage> --yes
```

Le script arrête `rcord-server`, restaure sous l’utilisateur `rcord`, puis redémarre le service ; il le laisse arrêté si la restauration échoue. À la main :

```bash
rcord-cli admin restore <dossier de sauvegarde> --yes
```

### Mettre à jour

1. Faites une sauvegarde.
2. Remplacez les binaires (relancez `deploy-pi.sh`, ou recompilez et recopiez).
3. Redémarrez `rcord-server`.

Au démarrage, le serveur applique les migrations en attente. Avant, il copie la base dans `backups/pre-migration-<ancienne>-to-<nouvelle>-<horodatage>.db`. Les migrations publiées ne sont jamais modifiées.

> [!WARNING] Le CLI migre aussi
> Toute commande du nouveau `rcord-cli` qui ouvre la base applique d’abord les migrations, `admin backup` compris. Pour garder une copie d’avant la mise à jour, prenez-la avec le binaire encore installé.

## Variables .env exactes

::env DATABASE_URL RCORD_DATA_DIR RCORD_ATTACHMENT_DIR RCORD_TOTP_SECRET RCORD_OAUTH_ENC_KEY RCORD_BACKUP_KEEP RCORD_BACKUP_COPY_TO

## Vérification

```bash
ls -la /var/lib/rcord/backups/
cat /var/lib/rcord/backups/rcord-<horodatage>/manifest.json
```

Essayez une restauration sur une machine de test avant d’en avoir besoin.

## Ce qu’une sauvegarde ne contient pas

- La clé qui chiffre les secrets de double authentification. Sans la même valeur de `RCORD_TOTP_SECRET`, une base restaurée ne peut plus les déchiffrer.
- La clé `RCORD_OAUTH_ENC_KEY` : sans elle, les jetons des connexions sont illisibles et chaque membre doit relier ses comptes.
- Le dossier `official-bot` : après une restauration, `rcord-server` refait le jeton de Nex de lui-même.
- Les clés de chiffrement de bout en bout des membres : elles ne quittent jamais leurs appareils.

## La purge

La purge tourne toutes les 30 minutes dans le serveur. Elle supprime les sessions expirées, les envois jamais rattachés à un message, les fichiers orphelins, et applique les durées de conservation quand elles sont réglées.

```bash
rcord-cli admin purge
```

## Erreurs fréquentes

| Symptôme | Cause et remède |
| --- | --- |
| `rcord-cli admin backup` échoue | La base est en mémoire : la sauvegarde exige une `DATABASE_URL` sur fichier. |
| La restauration refuse et rappelle d’arrêter le serveur | L’option `--yes` manque, ou `rcord-server` tourne encore. |
| La double authentification ne marche plus après une restauration | `RCORD_TOTP_SECRET` diffère de celui de la sauvegarde. |
| Le CLI a ouvert une autre base | `DATABASE_URL` n’était pas chargé : sans elle, le CLI ouvre et migre `data/rcord.db` du dossier courant. |
