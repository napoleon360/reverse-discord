# Jalon J51b-1 — Nex : niveaux, XP vocale, cartes de rang et classements

4 décembre 2026. Ce fichier donne le détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 8, 9, 11 et 13). J51b-1 est la première passe de J51b, posée sur le socle de J51a-1, le kit d’interface de J51a-ui et la sécurité de J51a-2. La fiche de parité, marquée ligne par ligne, est `docs/parite/nex-rcord-niveaux.md`.

## Ce qui a été livré

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| Logique pure | `core/levels.py` | Courbes `linear` et `exponential` (bornes : niveau 1 000, 10^12 XP), progression, tableau des paliers. Analyseur tolérant des multiplicateurs (mentions, identifiants, `booster`, virgule ou point). Multiplicateur combiné, différences de rôles de récompense, gabarit d’annonce, semaine ISO et mois en UTC, anti-farm, barre de progression. `ImageCache`, un cache LRU à expiration. |
| Base | `core/migrations.py`, `core/xp_store.py`, `core/store.py` | Migration v4, précédée d’une copie de la base, avec six tables : `xp_settings`, `xp_profiles`, `xp_multipliers`, `xp_exclusions`, `xp_rewards` et `xp_backgrounds`. Contraintes `CHECK` sur toutes les bornes. Les écritures d’XP sont atomiques : lecture puis écriture dans la même transaction. Les compteurs de semaine et de mois sont remis à zéro à la volée. Le recalcul des niveaux suit un changement de formule dans la même transaction. Les tables sont ajoutées à `GUILD_TABLES` (effacement et purge à 30 jours). |
| Service | `core/xp_service.py` | `LevelsService.grant_xp(guild, user, amount, *, channel_id, messages, voice_seconds, period, announce)`, réutilisable par J51b-2 (`host.levels`). Synchronisation des rôles d’un membre ; resynchronisation du serveur en arrière-plan, 10 changements toutes les 15 s. Annonces en salon (texte ou embed avec barre) ou en MP (texte seul, avec le nom au lieu de la mention), mentions limitées au membre. |
| Cog | `cogs/levels.py` | Étape XP de la chaîne `on_message`, après les filtres. Relevé vocal toutes les 60 s depuis le cache du gateway. Les 14 commandes `/xp` et le menu de message « Fond de carte XP ». Panneaux et routes, classement automatique, quatre rubriques de `/config voir`. |
| Carte et fonds | `core/png_engine/cards.py`, `core/png_engine/backend.py`, `core/media.py`, `core/safe_fetch.py` | Carte de 900 × 280 avec teinte de fond et image ré-encodée. `load_image` accepte une limite de taille. Module `media` partagé avec l’accueil : image de l’instance, effacement différé d’un aperçu, chaîne fil › salon › catégorie. `check_image_url` vérifie le https, la liste de domaines, le port 443 et l’adresse publique ; `fetch_image` se limite à 5 Mo, en https et sans redirection. |
| Raccords | `core/guilds.py`, `core/host.py`, `core/config.py`, `app.py`, `cogs/config.py`, `cogs/help.py`, `core/sections.py`, `ui/palette.py`, `locales/*.json` | États vocaux (`voice_members`, `VoiceMember`), lecture d’une pièce jointe signée de l’instance, `NEX_XP_IMAGE_HOSTS`, intent `GUILD_VOICE_STATES`. Avertissement d’intent dans `/config diagnostic`, catégorie « Niveaux » de `/help`, couleur de catégorie. 1 386 clés FR et EN. |

Le protocole, le serveur Rust et les SDK n’ont pas changé.

## Défauts trouvés par les tests et corrigés

| Défaut | Comment il est apparu | Correction |
| --- | --- | --- |
| `/xp config general gain_min:60 gain_max:60` échouait (`CHECK gain_min <= gain_max`). | Test réel. | `XpStore.update` écrivait les colonnes une par une, et le nouveau minimum dépassait l’ancien maximum. Toutes les colonnes passent maintenant dans un seul `UPDATE` ; un test unitaire couvre le cas. |
| `/xp rang` répondait « erreur inattendue » (`BuilderError` sur `attachments=`). | Test unitaire. | La réponse avec fichier après un `defer` public passe par `edit_original`, qui ajoute `attachments=[]`. |
| Une réponse avec fichier pouvait échouer si le SDK avait déjà différé la réponse en privé (téléchargement lent, menu contextuel limité à 3 s). | Relecture. | `publish` règle d’abord le garde, puis diffère en public. Si le différé privé a eu lieu, la carte part en suivi public et la réponse privée est supprimée. Deux tests unitaires simulent une pièce jointe lente. |
| Un fond par lien stocké était retéléchargé sans que l’adresse soit revérifiée. | Relecture. | `remote_image` repasse par `check_image_url`, avec la liste de domaines et le résolveur, avant tout téléchargement à froid. |
| La carte de rang n’avait pas de bouton « Fermer ». | Relecture de la consigne. | Ajouté ; la fermeture est vérifiée contre un vrai serveur. |

## Tests

- Unitaires, `tests/test_levels.py` (58 tests) :
  - formules et bornes, analyseur de multiplicateurs et alias `booster`, différences de récompenses, gabarits d’annonce ;
  - `ImageCache`, anti-SSRF (http, domaine, port, IP de métadonnées, nom introuvable) et états vocaux lus depuis le gateway ;
  - XP des messages (délai, robots, webhooks et automatisations, AutoMod, anti-farm, exclusions, multiplicateurs) et XP vocale (deux humains actifs, muet, robot, écart plafonné) ;
  - récompenses (cumuler, remplacer, rétrogradation, refus des rôles sensibles, trop hauts ou non délégables, recalcul après une formule) et annonces (salon du message, salon dédié en embed, MP en texte seul, désactivées) ;
  - carte PNG de 900 × 280, publique, sans `40111`, avec « Fermer » ;
  - fonds : couleur, lien, cache, pièce jointe, réinitialisation, différé automatique, lien revérifié à froid ;
  - classements (pages, filtres, semaine, membres partis, classement automatique) et administration ;
  - chaque contrôle des panneaux mène à une route, aperçu de courbe, menus des rubriques, diagnostic de l’intent vocal, effacement des tables.
- Migration v4 avec copie préalable de la base, dans `tests/test_storage.py`. Mises à jour de `tests/test_commands.py`, `tests/test_panels.py` et `tests/test_i18n.py` (parité FR et EN, familles de clés), puis `NoPrefixSyntax`, qui parcourt tout le catalogue.
- Réel, `tests/test_live_levels.py` : serveur éphémère, 13 vrais comptes, Nex dans le même processus. Le scénario enchaîne :
  1. réglages, puis changement de formule confirmé ;
  2. récompense de niveau 1 ;
  3. un message bloqué par l’AutoMod, qui ne rapporte rien ;
  4. `/xp rang` : vrai PNG de 900 × 280 et texte alternatif, puis « Fermer » ;
  5. un passage de niveau annoncé et le rôle réellement attribué ;
  6. `/xp fond` refusé en http et pour l’IP de métadonnées ;
  7. un aperçu de couleur appliqué ;
  8. une vraie image envoyée, puis le menu « Fond de carte XP » (refusé à un autre membre, appliqué par l’autrice) ;
  9. `/xp classement` sur deux pages, puis filtré par messages et par semaine ;
  10. `/xp add`, qui attribue la récompense, puis `/xp set`, qui la retire, sans annonce.

  Durée : 33 s.
- Régression : `tests/test_live_security.py` relancé (46 s).
- CI du commit du jalon `ef47b0a` : run `47317019885` vert (`rust` 1 164 tests passés, 1 ignoré ; `sdk` : Nex 342 tests sous Linux, 4 sautés, `test_png` 14 avec Pillow, Pyright 0 erreur ; `deny` ×2).

## Initiatives

Anti-farm.

- Problème réglé : le guide de modération de Discord cite le spam pour gagner de l’XP. Sans garde, des messages d’une lettre ou répétés font monter un membre.
- Où le trouver : actif par défaut ; bouton « Couper l’anti-farm » ou « Activer l’anti-farm » de la rubrique « Niveaux » de `/config voir` ; option `anti_farm` de `/xp config general`.
- Ce qu’il fait : un message de moins de 3 lettres, ou identique au précédent du même membre (casse et espaces ignorés), compte dans les statistiques mais ne rapporte pas d’XP.
- Comment le désactiver : `/xp config general anti_farm:non`, ou le bouton de la rubrique.

Tableau des paliers avant un changement de formule.

- Problème réglé : changer de formule recalcule tous les niveaux et peut retirer des rôles. L’administrateur doit voir l’effet avant de confirmer.
- Où le trouver : à chaque changement de `formule`, `base` ou `facteur` par `/xp config general`, ou par le bouton « Formule… » de la rubrique « Niveaux ».
- Ce qu’il fait : affiche la courbe avant et après, l’XP totale requise aux niveaux 1, 5, 10, 20, 50 et 100, et le nombre de membres dont le niveau change. Rien n’est appliqué avant « Confirmer ».
- Comment le désactiver : pas de réglage. C’est l’étape de confirmation demandée par la consigne ; elle ne change rien tant qu’elle n’est pas confirmée.

Statistiques d’activité sur la carte.

- Problème réglé : la carte ne montrait que le niveau. Un membre veut aussi voir son activité.
- Où la trouver : sur la carte de `/xp rang`, deux lignes donnent l’XP totale et les messages, puis le temps vocal et l’XP de la semaine.
- Comment la désactiver : pas de réglage ; pour la retirer, vider `lines` dans `rank_file` de `cogs/levels.py`.

Test d’une annonce.

- Problème réglé : vérifier le texte et le style d’une annonce sans attendre un vrai passage de niveau.
- Où le trouver : bouton « Tester » de la rubrique « Annonces et classement » et de `/xp config annonces`.
- Ce qu’il fait : affiche en éphémère l’annonce rendue avec votre profil ; rien n’est publié.
- Comment le désactiver : il n’agit que sur demande et ne change aucun réglage. Pour le retirer, supprimer la route `xpn:test`.

## Non fait

- Essai réel par un humain : **non essayé**. Rien n’a été lancé à la main sur un vrai serveur.
- XP vocale, fond par lien distant réel, classement automatique et annonces en MP : couverts par les tests unitaires seulement. Le test réel ne joint pas de salon vocal, ne télécharge rien hors de l’instance et ne laisse pas passer 5 minutes.
