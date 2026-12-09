---
title: Musique de Nex, yt-dlp et ffmpeg
nav: Musique de Nex
group: nex
order: 2
summary: Sources audio réellement prises en charge, dépendances exactes, réglages pour Raspberry Pi et dépannage de /music.
---

Nex joue dans un salon vocal par serveur, sur plusieurs serveurs à la fois. `/music play` est l’entrée principale.

## Sources audio prises en charge

| Source | Comment | Dépendances |
| --- | --- | --- |
| YouTube | Recherche par nom, lien, playlist | `yt-dlp` et ffmpeg |
| SoundCloud | Lien, ou `/music search` avec la source `soundcloud` | `yt-dlp` et ffmpeg |
| Bandcamp | Lien | `yt-dlp` et ffmpeg |
| Stations intégrées | `/music radio` : quatre boucles Ogg Opus livrées avec Nex (lofi calme, pluie, vagues, carillon) | aucune |
| Fichiers locaux | Fichiers de `NEX_MUSIC_DIR` | ffmpeg pour MP3, FLAC, WAV et M4A ; aucune pour Ogg Opus |
| Flux `https://` direct | Adresse d’un flux | ffmpeg, sauf flux Ogg Opus |

Spotify, Deezer et Apple Music ne sont pas pris en charge : ces services ne donnent pas de flux lisible sans compte, et Nex le dit dans sa réponse.

> [!NOTE] Pas de cookies
> Nex ne lit aucun fichier de cookies et ignore les fichiers de configuration de `yt-dlp`. Il n’y a rien à exporter depuis votre navigateur, et aucun compte YouTube n’est utilisé. Un titre qui exige une connexion reste illisible.

## Prérequis

- Nex installé et connecté : voir [Déployer Nex](/guides/nex).
- L’intent **États vocaux** et les permissions **Se connecter** et **Parler** dans les salons vocaux.
- Un accès sortant en HTTPS (port 443) vers YouTube, SoundCloud et Bandcamp. Aucun port entrant de plus.

## Étapes

1. Installez ffmpeg.

```bash
sudo apt install ffmpeg
```

Sous Windows, installez ffmpeg et mettez-le dans le `PATH`, ou posez `NEX_FFMPEG` vers son chemin complet.

2. Vérifiez `yt-dlp`. Il fait partie des dépendances de `pyproject.toml` : `run-nex.ps1` et `install-pi.sh` l’installent. À la main :

```bash
sudo /opt/nex-rcord/venv/bin/python -m pip install --upgrade yt-dlp
```

3. Redémarrez Nex, puis contrôlez la chaîne média.

```bash
sudo systemctl restart nex-rcord
cd /opt/nex-rcord && sudo -u nex env NEX_YTDLP_JS=aucun venv/bin/python -m nex_rcord doctor
```

4. Dans rcord, rejoignez un salon vocal et lancez `/music play` avec un titre.

### Régler le rôle DJ et le départ automatique

```text
/music djrole <rôle>
/music idle <délai>
```

`/music skip`, `/music stop` et `/music clearqueue` sont directs pour l’auteur du morceau, le rôle DJ et le staff ; sinon, ils passent par un vote de la moitié des auditeurs. Quand plus personne n’écoute, Nex quitte le salon après 3 minutes par défaut (de 30 s à 1 h).

## Variables .env exactes

::nexenv NEX_FFMPEG NEX_YTDLP NEX_YTDLP_JS NEX_MUSIC_DIR NEX_MUSIC_MAX_MINUTES

## Vérification

- `/config diagnostic` : le champ « Chaîne média et outils » donne la présence et la version de `yt-dlp`, de ffmpeg, de `Pillow` et de `tzdata`, et l’état du moteur JavaScript.
- `/music play station:lofi` joue sans ffmpeg ni réseau : si la station s’entend, le vocal de Nex fonctionne et le problème vient de la chaîne en ligne.
- `/music nowplaying` republie le lecteur, avec la barre de progression et les boutons.

## Le moteur JavaScript et le Raspberry Pi

`yt-dlp` sait lancer un moteur JavaScript (`deno`, `node`, `bun` ou `quickjs`) pour certains titres de YouTube. Sous systemd, l’unité le désactive (`NEX_YTDLP_JS=aucun`) : un tel moteur compile du code en mémoire, ce que `MemoryDenyWriteExecute=true` interdit. Sans moteur, la recherche et la lecture marchent ; certains titres peuvent manquer.

Si des titres deviennent illisibles, installez `deno`, puis ouvrez une surcharge de l’unité :

```bash
sudo systemctl edit nex-rcord
```

```ini
[Service]
Environment=NEX_YTDLP_JS=deno
MemoryDenyWriteExecute=false
```

## Limites de l’unité systemd

| Limite | Valeur | Effet |
| --- | --- | --- |
| `MemoryHigh` | 384M | Seuil de pression mémoire. |
| `MemoryMax` | 512M | Plafond, processus ffmpeg compris. |
| `TasksMax` | 128 | Chaque fil d’exécution de ffmpeg compte. |

Nex lance un ffmpeg par serveur qui écoute de la musique. `systemctl status nex-rcord` affiche la consommation réelle ; relevez les limites par `sudo systemctl edit nex-rcord` si plusieurs serveurs écoutent en même temps.

```ini
[Service]
MemoryMax=768M
TasksMax=192
```

## Garde-fous de la musique en ligne

- `yt-dlp` est lancé sans interpréteur de commandes, en liste d’arguments ; une saisie qui commence par `-` est refusée.
- Seuls les extracteurs YouTube, SoundCloud et Bandcamp sont permis.
- Nex tire le flux lui-même, en HTTPS vérifié, et refuse les adresses privées, locales et de métadonnées à chaque redirection. ffmpeg ne reçoit qu’un tube, jamais une adresse.
- Un titre est plafonné à `NEX_MUSIC_MAX_MINUTES` (180 par défaut), une playlist à 50 titres, deux extractions au plus tournent à la fois.
- Chaque membre garde 10 playlists de 100 morceaux et 200 morceaux aimés, propres au serveur.

## Erreurs fréquentes

`/music play` et `/music search` disent toujours la cause et le remède, en français ou en anglais. La fin de la sortie de `yt-dlp` va dans le journal de Nex, jamais dans le salon.

| Symptôme | Cause et remède |
| --- | --- |
| Nex répond que ffmpeg est absent | Installez ffmpeg, ou corrigez `NEX_FFMPEG`. |
| Nex répond que `yt-dlp` est absent ou coupé | Le module manque, ou `NEX_YTDLP=aucun`. |
| Nex répond que `yt-dlp` est dépassé | YouTube a changé : mettez `yt-dlp` à jour, puis redémarrez Nex. |
| Un titre exige un moteur JavaScript | Essayez un autre titre ou SoundCloud, ou activez `NEX_YTDLP_JS` comme ci-dessus. |
| ffmpeg échoue sous systemd seulement | `MemoryDenyWriteExecute=true` gêne ce binaire : passez-le à `false` dans la surcharge de l’unité. |
| Le volume ou le filtre ne s’entend pas | Sans ffmpeg, seuls 100 % et 0 % s’entendent. |
| Nex ne voit pas ses auditeurs | L’intent **États vocaux** manque : `/config diagnostic` le signale. |
| Pour interdire toute sortie vers ces sites | `NEX_YTDLP=aucun` dans `nex.env`. |
