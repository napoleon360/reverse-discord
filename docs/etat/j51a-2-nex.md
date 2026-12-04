# Jalon J51a-2 — Nex : sécurité, captcha, accueil, panneaux de rôles et purge au bannissement

4 décembre 2026. Ce fichier donne le détail du jalon ; le résumé est dans `ETAT_PROJET.md` (sections 1, 2, 8, 11 et 13). J51a-2 est la seconde passe de J51a, posée sur le socle de J51a-1 et le kit d’interface de J51a-ui. La fiche de parité, marquée ligne par ligne, est `docs/parite/nex-rcord-securite-accueil.md`.

## Ce qui a été livré

| Partie | Fichiers | Contenu |
| --- | --- | --- |
| AutoMod | `core/automod.py`, `cogs/security.py` | Neuf règles : spam, doublons, mentions, majuscules, emojis, zalgo, invitations, liens et mots interdits (contournements compris). Étape `automod` de la chaîne et nouvelle vérification des messages modifiés. Actions par le moteur de sanctions, exemptions de salons (catégories et fils compris) et de rôles, anti-rafale de 30 s. Aperçu `/config automod tester`. |
| Anti-raid | `cogs/security.py`, `core/locks.py` | X arrivées en Y secondes, verrouillage par surcharge de `@everyone` (origine `raid`), levée automatique ou manuelle avec restauration exacte. Comptes trop jeunes expulsés ou mis en quarantaine. |
| Anti-nuke | `cogs/security.py` | Lecture du journal d’audit toutes les 10 s, avec reprise après le dernier identifiant vu ; retrait des rôles dangereux, journal, MP au propriétaire en texte seul ; membres de confiance. |
| Captcha | `core/captcha.py`, `core/png_engine/captcha.py`, `cogs/security.py` | Image PNG (caractères décalés et tournés, courbes, bruit) dans le salon de vérification ; code tapé ou fenêtre ; défi textuel sans image, désactivable ; 2 min, tentatives, expulsion, statistiques ; bouton « Préparer le salon ». |
| Accueil | `core/welcome.py`, `core/safe_fetch.py`, `cogs/welcome_roles.py` | Arrivée et départ en texte, embed ou carte PNG ; variables et ordinaux ; fond distant protégé contre la SSRF ; aperçu et test ; MP en texte seul. |
| Rôles | `core/assign.py`, `core/welcome_store.py`, `cogs/welcome_roles.py` | Autoroles en quatre modes (différés persistants), règlement à bouton durable, panneaux de rôles (boutons ou menu, choix unique, maximum, rôle requis), rôle de masse. |
| Événements | `core/events.py` | `EventHub` : arrivées, départs (départ silencieux après une expulsion de Nex), vérification, tâches périodiques et différées. |
| Purge au bannissement | `cogs/moderation.py`, `core/sanctions.py` | `supprimer_messages` sur `/mod ban` (défaut `aucune`) et `/mod softban` (défaut `24h`). |
| Base | `core/migrations.py`, `core/security_store.py`, `core/welcome_store.py` | Migration v3, précédée d’une copie de la base : 14 tables (`automod_rules`, `automod_entries`, `automod_exemptions`, `security_settings`, `raid_lockdowns`, `nuke_trusted`, `captcha_challenges`, `welcome_settings`, `autoroles`, `pending_autoroles`, `rules_settings`, `role_panels`, `role_panel_entries`, `role_panel_counters`) et la colonne `channel_locks.origin`. |
| Présentation | `core/sections.py`, `locales/*.json`, `cogs/config.py`, `cogs/help.py` | Neuf rubriques de `/config voir` modifiables sur place (AutoMod, anti-raid, anti-nuke, captcha, arrivée, départ, autoroles, règlement, panneaux de rôles) ; commandes dans `/help` ; 1 079 clés FR et EN ; `/config diagnostic` étendu (AutoMod, anti-nuke, autoroles). |

Côté Rust, un seul ajout : le test `author_purge_keeps_messages_older_than_the_window` (`crates/rcord-db/src/repos/moderation_tests.rs`). Le paramètre `delete_message_seconds` du bannissement existe depuis J5, avec son journal d’audit et son test e2e. Le protocole, le serveur et le SDK n’ont pas changé.

## Défauts trouvés par les tests et corrigés

| Défaut | Comment il est apparu | Correction |
| --- | --- | --- |
| Sur un vrai serveur, Nex n’attribuait aucun rôle : les autoroles, le captcha, le règlement et les panneaux répondaient 403 « missing permission ». | Test réel : le captcha était posté, mais le rôle non vérifié n’arrivait jamais. Une sonde a isolé l’appel. | Sur rcord, attribuer ou retirer un rôle exige « Gérer le serveur » (`authority` de `roles.rs`), et non `MANAGE_ROLES`. Constante `GRANT_ROLES`, vérifiée par les commandes, les panneaux et `/config diagnostic` ; README mis à jour. |
| Un rôle portant une permission que Nex n’a pas était accepté au réglage, puis l’attribution échouait en 403. L’anti-nuke tentait aussi de retirer des rôles administrateurs. | Relecture du serveur (`assignable` de `roles.rs`, `can_grant`), confirmée par une sonde : ajout d’un rôle `CONNECT` accepté (tenu par `@everyone`), retrait de rôles `MANAGE_WEBHOOKS` et `ADMINISTRATOR` refusé. | `assignable_role` refuse un rôle dont Nex n’a pas toutes les permissions, avec la raison ; l’anti-nuke liste ces rôles comme conservés sans appel inutile ; le panneau anti-nuke l’explique ; le faux serveur des tests applique la règle. |
| « Préparer le salon » répondait 404. | Test réel. | Nex masquait `@everyone` avant de se donner sa propre surcharge et perdait la vue du salon. Ordre corrigé : Nex, le rôle non vérifié, puis `@everyone` ; un test unitaire vérifie cet ordre. |
| L’alerte de raid n’arrivait jamais au journal. | Test réel. | Le verrouillage fermait aussi le salon du journal. Le salon du journal et le salon de vérification ne sont plus verrouillés. |
| L’aperçu d’une carte échouait (`BuilderError` sur `attachments=`). | Test unitaire. | `edit_original(files=…)` passe `attachments=[]`. |
| Une arrivée de raid, puis son départ, étaient annoncés. | Test unitaire. | Les arrivées d’un raid ne sont ni accueillies ni annoncées à leur départ ; une expulsion par Nex rend le départ silencieux (`EventHub.hush`). |
| Le menu d’un panneau retirait les rôles non choisis : un menu partagé ne connaît pas les rôles du membre qui l’ouvre. | Relecture. | Sémantique de bascule : choisir un rôle détenu le retire, choisir un rôle absent l’ajoute. |
| 50 salons exemptés demandés, alors que le menu de salons en retient 25. | Test de tous les contrôles des panneaux. | 25 salons par règle. |

## Tests

- Unitaires : `tests/test_automod.py` (23), `tests/test_security.py` (26), `tests/test_welcome.py` (32), migration v3 dans `tests/test_storage.py`, parité FR et EN, `NoPrefixSyntax` ; un test parcourt tous les contrôles des nouveaux panneaux et vérifie que chaque identifiant mène à une route.
- Réel, `tests/test_live_security.py` : serveur éphémère, vrais comptes, Nex dans le même processus avec un tirage déterministe (`random.Random(2051)`). Le scénario enchaîne :
  1. AutoMod : un message bloqué, effacé et journalisé, puis un message modifié et effacé ;
  2. le captcha PNG posté dans le salon de vérification, une mauvaise réponse, puis le bon code ;
  3. le défi sans image réussi ;
  4. la carte de bienvenue publiée après la vérification ;
  5. le règlement accepté ;
  6. un panneau de rôles basculé ;
  7. l’anti-raid déclenché puis levé ;
  8. un bannissement avec `supprimer_messages:1h` qui efface les messages récents.
  Durée : 47 s.
- Rust : `author_purge_keeps_messages_older_than_the_window` (un message dans la période, un plus ancien conservé).

## Initiative

Aperçu des filtres AutoMod sur un texte de test.

- Problème réglé : savoir, avant d’activer une règle ou d’ajouter un mot, ce qu’elle bloquerait, sans piéger un vrai membre.
- Où la trouver : `/config automod tester texte:…`, et le bouton « Tester un texte » du panneau AutoMod (fenêtre).
- Ce qu’elle fait : la réponse, éphémère, passe en revue les neuf règles, actives ou non, et marque celles que le texte déclencherait. Rien n’est publié, supprimé ni sanctionné ; l’anti-spam et l’anti-doublons sont écartés de l’aperçu, car ils dépendent de l’historique.
- Comment la désactiver : elle n’agit que sur demande et ne change aucun réglage. Pour la retirer, supprimer la commande `("config", "automod", "tester")` et la route `am:test` de `cogs/security.py`.

## Non fait

- Captcha imposé à tous les arrivants pendant un raid seulement : hors de la consigne. La règle AutoMod native `raid` de rcord (`hold_newcomers`) couvre ce besoin.
- Essai réel par un humain : **non essayé**. Rien n’a été lancé à la main sur un vrai serveur.
