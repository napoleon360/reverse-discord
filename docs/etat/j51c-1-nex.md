# Jalon J51c-1 — Nex : musique et radio multi-serveurs, tickets

4 décembre 2026. Ce fichier donne le détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 11 et 13). J51c-1 est la première passe de J51c. Elle repose sur le socle de J51a-1, le kit d’interface de J51a-ui, la règle des surcharges de J51a-2 et les contrats du SDK 0.3 (J50a, J50b). La fiche de parité, marquée ligne par ligne, est `docs/parite/nex-rcord-musique-tickets.md`.

## Ce qui a été livré

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| Base | `core/migrations.py`, `core/store.py` | Migration v6, précédée d’une copie de la base (`pre-migration-v5-to-v6`), avec neuf tables : `music_settings`, `music_playlists`, `music_tracks`, `music_likes`, `ticket_settings`, `ticket_categories`, `ticket_questions`, `ticket_counters` et `tickets`. Les `CHECK` posent les bornes (volume de 0 à 200, départ de 30 s à 1 h, 5 questions, statuts et dates de fermeture cohérents, réponses de 12 000 caractères au plus) ; un index unique partiel garantit un seul ticket ouvert par membre et par catégorie. Les neuf tables sont dans `GUILD_TABLES` et suivent l’effacement d’un serveur. |
| Sources audio | `core/audio_sources.py`, `assets/stations/*.opus` | Lecture des pages Ogg Opus (stations, fichiers, flux), encodeur ffmpeg facultatif (`find_ffmpeg`, `NEX_FFMPEG`). Flux HTTPS : résolution, refus des adresses privées ou locales, connexion à l’adresse vérifiée, TLS vérifié avec le nom d’hôte, aucune redirection, découpage `chunked`, en-têtes plafonnés à 16 Kio ; ffmpeg ne reçoit que des octets par son entrée standard. Bibliothèque confinée à `NEX_MUSIC_DIR`. Quatre stations de 20 à 24 s (lofi calme, pluie, vagues, carillon), synthétisées pour rcord (sinusoïdes et bruit filtré, aucune source extérieure) et encodées en Opus de 20 ms. |
| Lecteur | `core/player.py`, `core/music.py` | Une session par serveur. `PlaybackClock` donne la position exacte (pause, recherche, vitesse du filtre). Chaque lancement porte un `play_token` : une fin obsolète est ignorée. Une coupure relance la source jusqu’à 3 fois (1 s d’attente, recherche à la position atteinte ; un direct repart de 0), puis le morceau est passé. Le `Feed` tamponne les trames et envoie du silence en cas de manque, pour tenir 50 paquets par seconde. Lien vocal perdu : la session s’arrête proprement. |
| Musique | `cogs/music.py`, `core/music_store.py` | `/music` et ses 17 sous-commandes. Lecteur unique par serveur, publié comme message du salon (la commande répond en éphémère), à identifiants persistants, édité au plus une fois toutes les 4 s avec une barre de progression. Contrôles réservés au même salon vocal ; vote à la moitié arrondie au-dessus des auditeurs non sourds ; auteur du morceau, rôle DJ et staff directs. Volume de 0 à 200 % (50 % par défaut) et filtres par ffmpeg, gardés par serveur. Playlists (10 de 100 morceaux) et 200 morceaux aimés par membre et par serveur, avec autocomplétion. Départ automatique après 3 min par défaut. Rubrique « Musique » de `/config voir`. |
| Tickets | `cogs/tickets.py`, `core/ticket_store.py` | `/ticket setup` (panneau scellé de 10 catégories au plus : nom, émoji, description, rôle du staff, catégorie de salons, 5 questions), salon des journaux, publication du panneau d’ouverture public (boutons, ou menu au-delà de 5). Ouverture : réservation par le compteur atomique, création de `ticket-0042`, surcharges dans l’ordre Nex, staff, auteur, `@everyone`, puis seulement l’accueil avec les réponses ; compensation si une étape échoue. Prise en charge, libération, première réponse du staff (observateur de la chaîne `on_message`). Fermeture par fenêtre avec raison, auteur en lecture seule, transcript en pièce jointe dans les journaux, résumé en MP texte seul. Réouverture par le staff pendant 10 min, puis suppression du salon par le balayage (30 s), qui survit à un redémarrage et attend la livraison du transcript. `/ticket stats` par période. Rubrique « Tickets » de `/config voir`. |
| Transcript | `core/transcript.py` | HTML autonome : en-tête (catégorie, auteur, dates, raison, prise en charge, première réponse, réponses du formulaire), messages, embeds, noms des pièces jointes. Tout le texte est échappé ; CSP `default-src 'none'`, aucun script, aucune image distante. |
| Raccords | `app.py`, `core/config.py`, `core/host.py`, `cogs/__init__.py`, `cogs/help.py`, `cogs/config.py`, `locales/*.json`, `README.md`, `.env.example` | `NEX_FFMPEG` et `NEX_MUSIC_DIR` ; fermeture des sessions vocales à l’arrêt de Nex (`host.closers`) ; catégories « Musique » et « Tickets » du centre d’aide ; lignes du diagnostic (ffmpeg, connexion et parole, salons et permissions, salon des journaux, transcripts en attente). 359 clés FR et EN, 2 273 en tout, parité stricte. |

Le protocole, le serveur Rust et les SDK n’ont pas changé.

## Défauts trouvés et corrigés

| Défaut | Correction |
| --- | --- |
| Le lecteur était la réponse publique de la commande : son jeton d’édition expire et un second `/music radio` ne retirait pas l’ancien. | Le lecteur est un message du salon envoyé par l’`Outbox` ; la commande répond en éphémère ; l’ancien lecteur est retiré (boutons enlevés) quand un nouveau est publié. |
| Les fichiers des stations restaient ouverts à l’annulation d’une lecture (`ResourceWarning`). | Générateurs fermés par `contextlib.aclosing` ; fichier ouvert de façon synchrone, sans `to_thread` annulable. |
| Un salon de ticket supprimé à la main bloquait la place du membre. | `reconcile` compare les tickets ouverts aux salons du serveur et oublie ceux qui ont disparu ; le balayage fait de même quand la lecture répond 404. |
| Les réponses du formulaire étaient relues dans le message d’accueil, modifiable. | Elles sont stockées en base (`tickets.answers`) et reprises dans l’accueil, le transcript et la prise en charge. |
| Un lien vocal fermé par le serveur laissait la session croire qu’elle jouait. | `_session` arrête la session (`_lost`) dès que le lien est fermé, quelle que soit l’erreur. |
| Le transcript réel ne contenait que les auteurs et les heures. | Sans l’intent « Contenu des messages », rcord masque le texte lu par un robot : `/ticket setup` le signale, et le README le demande pour les tickets. |
| Le bouton Rouvrir de l’auteur était refusé par rcord (403 `40003`) : l’auteur est en lecture seule. | La réouverture est réservée au staff, dans le code et dans le texte de l’avis de fermeture. |
| `tests/test_live_music.py` a échoué une fois sous Python 3.11 (38,5 paquets par seconde pour 40), sur une machine chargée par d’autres travaux lancés en parallèle. Cause probable, non démontrée : le temps écoulé comptait toute la durée du second appel à `rcord-voice status`. | Un seul statut par échantillon pour les deux serveurs, daté au milieu de l’appel, sur 5 s ; deux passes vertes sous 3.11, une sous 3.13, toutes sur une machine au repos : elles ne distinguent pas un défaut de mesure de vrais paquets perdus sous charge. |
| Après un arrêt brutal de Nex (sans `leave`), l’ancien lecteur gardait ses boutons : un clic relançait la lecture sans rattacher le message, et un nouveau `/music radio` en publiait un second. | Un clic sur un lecteur que Nex ne connaît plus l’adopte comme lecteur du serveur ; un clic sur un lecteur périmé l’applique puis le retire (« remplacé par un plus récent »). Un arrêt propre retire toujours le lecteur. |

## Choix à valider

Pris sans question posée, repris en section 8 d’`ETAT_PROJET.md` :

1. Le volume passe par ffmpeg seulement : 50 % est le niveau de la source, 100 % double l’amplitude (+6 dB) avec un limiteur, 200 % la quadruple. Sans ffmpeg, seuls 0 % (silence) et 50 % s’entendent, et Nex le dit.
2. Les stations sont quatre boucles synthétisées pour rcord et livrées dans le dépôt ; aucune radio en ligne n’est préréglée.
3. Les liens sont en HTTPS seulement, sans YouTube ni Spotify ; Nex lit lui-même le flux et ffmpeg ne reçoit que des octets.
4. `stop` et `clearqueue` passent par le même vote que `skip` pour un membre qui n’est ni l’auteur, ni DJ, ni staff.
5. Les playlists et les morceaux aimés sont propres à un membre sur un serveur, et s’effacent avec les données du serveur.
6. Le départ automatique est actif par défaut, après 3 min sans auditeur ou sans lecture.
7. Le lecteur est un message du salon, et la commande qui le publie répond en éphémère.
8. Une réponse au formulaire d’un ticket fait 1 000 caractères au plus, pour tenir dans un champ d’embed (1 024 sur rcord).
9. Rouvrir un ticket est réservé au staff ; l’auteur passe en lecture seule à la fermeture.
10. Le transcript reste au staff, dans le salon des journaux ; l’auteur reçoit un résumé en message privé, en texte seul.

## Limites connues

- Les tests réels de musique et de tickets ne tournent pas en CI : le job `sdk` ne compile ni `rcord-server` ni `rcord-voice`.
- Un transcript garde les 2 000 derniers messages du ticket ; les pièces jointes y sont listées par leur nom, pas copiées.
- Sans l’intent « Contenu des messages », le transcript n’a que les auteurs et les heures.
- La file compte 100 morceaux au plus. Une radio en ligne en MP3 ou en AAC demande ffmpeg.
- Sur une machine chargée, la cadence peut passer sous 40 paquets par seconde (une mesure à 38,5 en test réel). Le SDK rattrape un retard de la boucle, mais un rattrapage de plus de 10 paquets dépasse la rafale admise par rcord.

## Tests

- Unitaires, nouveaux fichiers :
  - `tests/test_music.py` (29 tests) : horloge et positions, anti-SSRF (adresses privées, IP vérifiée avec l’en-tête Host, 302 refusé, 404, `chunked`, coupure), stations de plus de 15 s en paquets de robot, recherche, silence à 0 %, boucle, MP3 refusé sans ffmpeg, confinement de la bibliothèque, fin obsolète, relance à 1 s puis abandon, direct relancé à 0, morceau illisible passé, lien perdu, persistance et bornes, tampon du `Feed` ;
  - `tests/test_music_cog.py` (15 tests) : lecteur unique publié dans le salon et remplacé, lecteur orphelin adopté et lecteur périmé retiré, membre hors du vocal, permissions vocales manquantes, vote 1/2 puis 2/2, sourds non comptés, demandeur et rôle DJ, `stop`, `clearqueue`, `remove`, `move`, volume gardé, `join` qui déplace, `leave` réservé au DJ, une édition toutes les 4 s, départ après inactivité, autocomplétion, playlists et morceaux aimés ;
  - `tests/test_tickets.py` (16 tests) : compteur partagé entre deux connexions, plafonds, prise en charge et première réponse uniques, suppression qui attend le transcript, effacement avec le serveur, transcript anti-XSS, ouverture privée dans l’ordre des surcharges, prise en charge, transcript et MP texte seul, réouverture par le staff seulement puis suppression qui survit au redémarrage, salon gardé tant que le transcript n’est pas livré, échec d’ouverture qui libère la place, salon supprimé à la main, permissions manquantes de Nex, configuration réservée.
- Mis à jour : `tests/test_storage.py` (migration v6), `tests/test_i18n.py` (familles de clés), `tests/test_commands.py` et `tests/test_panels.py` (racines, rubriques, catégories d’aide).
- Suite complète : Python 3.13 avec ffmpeg et les tests réels, 467 sur 467 (1 sauté) ; Python 3.11 sans Pillow, comme la CI, 468 tests (2 sautés), seul échec la mesure de cadence ci-dessus, repassée ensuite. Le test du lecteur orphelin, ajouté après, porte le total à 469 ; `tests/test_music_cog.py`, `tests/test_tickets.py`, `tests/test_panels.py` et `tests/test_music.py` ont repassé (85 sur 85). Pyright strict à 0 erreur sous Windows et en `--pythonplatform Linux`.
- CI sur `766f0ad` : CI run `47438223890` **verte** : `rust` 1 164 tests passés, 1 ignoré, 36G libres en fin de job ; `sdk` : Nex 468 tests sous Linux, 10 sautés (les 7 tests réels et ceux qui demandent ffmpeg, absent de la CI), `test_png` 14 avec Pillow, Pyright 0 erreur ; `deny` ×2.
- Réels, contre un `rcord-server` et un `rcord-voice` éphémères (`tests/live_support.py` lance le SFU avec `Server(label, sfu=True)` et lit `rcord-voice status`) :
  - `tests/test_live_music.py`, deux fois (ffmpeg absent, `NEX_FFMPEG=aucun`, puis ffmpeg présent) : une application installée sur deux serveurs de deux propriétaires, refus hors du vocal, `/music radio` sur les deux serveurs, lecteur publié dans chaque salon, cadence de 40 à 60 trames par seconde mesurée au SFU sur les deux serveurs à la fois, `play` puis `skip` avec le lecteur édité, volume et filtre, `leave` sur l’un pendant que l’autre continue, puis `stop` et `leave` ;
  - `tests/test_live_tickets.py` : configuration par le panneau (catégorie, questions, rôle du staff, journaux, publication), ouverture par le bouton et la fenêtre, salon refusé à un troisième compte, écriture du membre et du staff, prise en charge avec réponses conservées, statistiques, fermeture par la fenêtre, pièce jointe `transcript-ticket-0001.html` téléchargée (doctype, CSP, messages, `<script>` saisi échappé), MP texte seul sans pièce jointe ni embed, auteur en lecture seule, réouverture refusée à l’auteur puis faite par le staff.

## Non essayé en conditions réelles

- Écoute humaine de la radio dans le client rcord (bureau et navigateur) : seule la cadence des paquets au SFU est mesurée.
- Flux HTTPS d’une vraie radio en ligne en Ogg Opus, et fichiers MP3 ou FLAC du dossier de musique avec ffmpeg.
- Nex sur Raspberry Pi avec ffmpeg et plusieurs serveurs qui jouent en même temps (charge du processeur), sous l’unité systemd et ses restrictions (`MemoryMax=256M`, `TasksMax=64`, `MemoryDenyWriteExecute`), jamais essayées avec ffmpeg.
- Suppression du salon d’un ticket 10 min après la fermeture, et reprise après un vrai redémarrage de Nex.
- Ouverture du transcript HTML téléchargé dans un navigateur.
