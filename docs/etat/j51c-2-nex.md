# Jalon J51c-2 — Nex : giveaways, événements, suggestions, anniversaires et vocaux temporaires

5 décembre 2026. Ce fichier donne le détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 8, 9, 11 et 13). J51c-2 est la deuxième passe de J51c. Elle repose sur le socle de J51a-1, le kit d’interface de J51a-ui, la règle des surcharges et des rôles de J51a-2, les tables d’activité de J51b-1 et les contrats du SDK 0.3 (J50a, J50b). La fiche de parité marquée ligne par ligne est `docs/parite/nex-rcord-communaute.md`.

## Ce qui a été livré

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| Base | `core/migrations.py`, `core/store.py` | Migration v7, précédée d’une copie de la base (`pre-migration-v6-to-v7`), avec vingt tables : `community_settings` ; `giveaways`, `giveaway_bonuses`, `giveaway_entries`, `giveaway_draws`, `giveaway_winners` ; `events`, `event_rsvps`, `event_reminders` ; `suggestion_settings`, `suggestion_counters`, `suggestions`, `suggestion_votes` ; `birthday_settings`, `birthdays`, `birthday_announcements`, `birthday_roles` ; `tempvoice_settings`, `tempvoice_hubs`, `tempvoice_channels`. Toutes rattachées à `guild_settings` (`ON DELETE CASCADE`) : `/config effacer-donnees` et la purge à 30 jours les vident. |
| Socle commun | `core/community.py`, `core/community_store.py` | `ZoneBook` (fuseau IANA par `zoneinfo`, repli `UTC` et `UTC±HH:MM` sans base), lecture `JJ/MM/AAAA HH:MM` (date impossible, passée ou heure sautée refusées), dates d’anniversaire (31/04 et 30/02 refusés, 29/02 fêté le 28 les années non bissextiles), tirage pondéré sans doublon, modèle de nom des vocaux (`{user}`, `{game}`, troncature à 64 caractères), réglages communs (fuseau, rôle des giveaways, rôle des organisateurs). |
| Giveaways | `cogs/giveaways.py`, `core/giveaway_store.py` | `/giveaway creer`, `modifier`, `end`, `list`, `reroll`. Brouillon scellé (bonus de rôles ×2 à ×10, conditions XP, vocal, messages, ancienneté, rôle) puis panneau public à boutons `nexp:` Participer et Quitter. Compteur édité au plus toutes les 10 s (5 éditions par passage). Tirage à l’échéance réclamé une seule fois en base (`giveaway_draws`), même après un redémarrage ou depuis une seconde connexion ; panneau supprimé : résultats republiés. Reroll avec les poids figés au tirage, sans reprendre un gagnant. |
| Événements | `cogs/events.py`, `core/event_store.py` | `/evenement creer`, `liste`, `annuler`. Panneau public Présent, Peut-être, Absent ; places limitées, liste d’attente ordonnée, promotion du premier avec MP texte seul ; rappels 1 h et 10 min avant, chacun réclamé une fois en base ; annulation annoncée par MP ; membre parti retiré de l’événement (et son remplaçant promu). |
| Suggestions | `cogs/suggestions.py`, `core/suggestion_store.py` | `/suggestion creer`, `top [statut] [miennes]`. Fiche publique numérotée, votes ✅/❌ modifiables et retirables, compteurs sur les boutons ; bouton Staff (menu des cinq statuts, raison en fenêtre), fiche mise à jour par le robot et MP texte seul à l’auteur (désactivable). |
| Anniversaires | `cogs/birthdays.py`, `core/birthday_store.py` | `/birthday menu` (sa date, la retirer), `/birthday liste` (10 par page, âge, membres partis écartés). Annonce dans le salon à l’heure réglée du fuseau du serveur, réclamée une fois par jour et par membre, rattrapée le jour même. Rôle du jour validé par la règle de J51a-2, retiré le lendemain avec jusqu’à 5 essais espacés de 15 min. |
| Vocaux temporaires | `cogs/tempvoice.py`, `core/tempvoice_store.py` | Hubs (5 au plus ; générateur natif de rcord refusé), modèle de nom, limite, catégorie, salon texte privé facultatif. Réservation en base avant la création (un salon par propriétaire), surcharges Nex puis propriétaire, déplacement, panneau public dans le chat du salon (Verrouiller, Masquer, Limite, Renommer, Mute All, Transférer) qui fusionne les surcharges sans écraser celles des autres. Suppression du salon vide après 15 s de grâce ; balayage des salons vides, orphelins ou restés en création. Membre que rcord interdit de déplacer : MP texte seul qui l’explique, une fois par heure. |
| Raccords | `app.py`, `cogs/__init__.py`, `cogs/help.py`, `cogs/config.py`, `core/events.py`, `core/guilds.py`, `core/sections.py`, `ui/palette.py`, `locales/*.json`, `README.md` | Catégorie « Communauté » de `/help` ; groupe « Communauté » de `/config voir` (cinq rubriques), `/config diagnostic` ; `VoiceChange` et `MemberLeave` pour les cogs ; `joined_at`, création de salons vocaux, déplacement, surcharges dans le port des guildes ; 428 clés FR et EN. |
| Serveur rcord | `crates/rcord-server/src/api/companion.rs`, `crates/rcord-server/src/api/interactions.rs` | `GET /guilds/{id}/members/{user_id}/joined` ouverte aux robots membres (ancienneté des giveaways) ; `POST /interactions` accepté dans le chat d’un salon vocal ou d’une conférence (toujours refusé dans un forum), sans quoi le panneau de contrôle d’un vocal temporaire ne répondait pas. Documenté dans `docs/protocol/rest-api.md`. |

Commandes : quatre racines (`giveaway`, `evenement`, `suggestion`, `birthday`) et douze sous-commandes ; Nex synchronise 21 commandes racines (plafond de 50) et aucun groupe ne dépasse 25 sous-commandes.

## Défauts trouvés et corrigés

| Défaut | Correction |
| --- | --- |
| Le panneau de contrôle d’un vocal temporaire est publié dans le chat du salon vocal ; rcord refusait toute interaction hors d’un salon texte (400 « interactions run in text channels only »). Trouvé par le test réel. | `interaction_access` accepte les salons à chat (`has_text_chat`) sauf les forums ; test `components_and_commands_work_in_the_chat_of_a_voice_channel_but_not_in_a_forum`. |
| La mention du propriétaire en tête du panneau rafraîchi s’affichait `\@membre`. | Édition avec `AllowedMentions.only_users(propriétaire)`. |
| La limite d’un vocal temporaire n’était pas gardée : le panneau la perdait au redémarrage. | Colonne `tempvoice_channels.user_limit` (`CHECK` de 0 à 99), reprise par le panneau. |
| Le rôle d’anniversaire enregistré pour un serveur encore sans ligne de réglages violait la clé étrangère. | `record_role` crée d’abord la ligne du serveur, dans la même transaction. |
| Un membre placé au-dessus de Nex qui rejoignait un hub ne recevait aucun retour. | MP texte seul (une fois par heure et par membre) et note dans la rubrique. |
| `{game}` ne vaut jamais autre chose que « Discussion » en production, sans que rien ne le dise. | Le formulaire du modèle le dit à l’enregistrement quand le modèle contient `{game}`. |

## Choix à valider

1. Un fuseau horaire par serveur, partagé par les événements et les anniversaires, `Europe/Paris` par défaut ; sans base IANA, seuls `UTC` et `UTC±HH:MM`.
2. Giveaways : deux boutons Participer et Quitter ; le bonus d’un membre est le plus fort de ses rôles (×2 à ×10, pas de cumul) ; 1 à 50 gagnants, 1 min à 60 jours, 25 en cours.
3. Le giveaway ne tire que des membres encore présents qui remplissent toujours le rôle requis ; les autres conditions sont vérifiées à la participation.
4. Événements : trois réponses, un second clic retire la sienne ; la liste d’attente promeut le premier, par MP ; un membre en attente qui reclique sur Présent quitte la file.
5. Rappels d’événement 1 h et 10 min avant, en MP, aux présents et aux « peut-être ».
6. Suggestions : 10 à 1 000 caractères, une par minute ; cinq statuts ; MP à l’auteur activé par défaut.
7. Anniversaires : annonce à 9 h par défaut ; le rôle du jour est retiré le lendemain, même si la rubrique a changé entre-temps.
8. Vocaux temporaires : 5 hubs ; salon supprimé dès qu’il est vide, après 15 s de grâce ; Verrouiller et Masquer accordent d’abord `CONNECT` et `VIEW_CHANNEL` aux présents.
9. Un membre que Nex ne peut pas déplacer reçoit un MP au plus une fois par heure.
10. Serveur : `POST /interactions` accepté dans le chat des salons vocaux et des conférences ; route `joined` ouverte aux robots membres.

## Limites connues

- `tests/test_live_community.py` ne tourne pas en CI (le job `sdk` ne compile pas `rcord-server`), comme les autres tests réels de Nex. Le lancer à la main avant de pousser une modification de ces modules.
- `{game}` vaut toujours « Discussion » : rcord ne transmet pas les présences aux robots et leur ferme `GET /users/{id}`.
- Le propriétaire du serveur, et tout membre placé au-dessus du rôle de Nex, n’obtient jamais de vocal temporaire : rcord impose la hiérarchie aux déplacements.
- Sans `tzdata` (Python Windows), seuls les fuseaux à décalage fixe sont acceptés ; l’heure d’été n’est alors pas suivie.
- Le compteur d’un giveaway est édité par passages de 5 : avec beaucoup de giveaways actifs, il peut rester plus de 10 s en retard.
- Non fait (repris en section 11) : menu de message « Reroll Giveaway » ; message d’annonce des anniversaires réglable ; lecture des panneaux à 390 px, jamais vérifiée dans un navigateur.

## Tests

- Nex : 523 tests (469 avant), dont `tests/test_giveaways.py` 10, `tests/test_events.py` 12, `tests/test_suggestions.py` 8, `tests/test_birthdays.py` 8, `tests/test_tempvoice.py` 12, `tests/test_storage.py` 16 (migration v7, cascade des vingt tables et effacement réel) et `tests/test_live_community.py` 1.
- Test réel : `/config voir` (cinq rubriques), giveaway publié puis tiré, liste d’attente et MP de promotion, vote et statut de suggestion avec MP, vocal temporaire verrouillé qui survit à un redémarrage de Nex pendant qu’un second membre crée le sien, puis disparaît quand il se vide, anniversaire annoncé au redémarrage avec son rôle.
- Python 3.13 (avec tzdata et les tests réels) : 521 sur 521, 1 sauté. Python 3.11 sans tzdata, tests réels sautés comme en CI : 521, 11 sautés. Pyright strict : 0 erreur sous Windows et `--pythonplatform Linux`.
- Rust : `cargo fmt`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test -p rcord-server --lib` (330), `e2e_j50_bot_api_v3` (10, dont le nouveau), `e2e_j45_bots_modals_voice` (4), `e2e_j38_channels_stage_screening_announcements` (10). SDK : Python 41, TypeScript 31.
- CI : run `47455902131` verte sur `1546484` (`rust` 1 166 tests passés, 1 ignoré ; Nex 521 sous Linux, 11 sautés ; Pyright 0 erreur ; `deny` ×2).

## Non essayé en conditions réelles

Rien n’a été essayé à la main. À faire sur un serveur avec plusieurs personnes, depuis l’interface : un giveaway avec conditions et bonus jusqu’au tirage, un reroll ; un événement complet avec liste d’attente et les deux rappels reçus ; une suggestion votée puis acceptée ; un anniversaire annoncé à l’heure réglée et son rôle retiré le lendemain ; un hub, le panneau cliqué dans le chat du vocal (Verrouiller, Masquer, Limite, Renommer, Mute All, Transférer) dans le client de bureau et le navigateur, puis le salon supprimé à vide.
