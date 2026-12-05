# Jalon J51d-2 — Retrait d’Echo, commandes intégrées et bot officiel dans l’interface

Jalon du 5 décembre 2026, sans question posée. Echo, le compagnon local du client, disparaît du serveur, du protocole, de la base, du client, des SDK, des tests actifs et de la documentation active. Il ne reste que comme trace datée : historique git, `docs/archive/`, comptes rendus et audits des jalons passés, lignes datées de `docs/etat/03` à `06` et du journal d’`ETAT_PROJET.md`, sections de migration. Ce que seul le client peut rendre devient des commandes intégrées de rcord ; tout le reste est servi par Nex, le bot officiel (J51d-1). Fiches de parité : `docs/parite/commandes-natives.md` et `docs/parite/echo-vers-nex.md` (section 8).

## Ce qui a été livré

- Serveur : `echo.rs`, `api/echo.rs` et `api/companion.rs` retirés. Plus d’absence, de statistiques, de `/recap` ni de `/ask` côté serveur, plus d’événements `AFK_NOTICE` et `AFK_RETURN`, plus de code `40069`, plus de section `echo` dans l’export, et le nom `echo` n’est plus réservé.
- Fonctions système gardées : compte `rcord`, alertes de connexion et de sécurité, « Ce n’était pas moi », annonces, notes de version et rapport de santé. Leur code est déplacé dans `repos/notices.rs`, `api/notices.rs`, `changelog.rs` et `rcord-proto/src/notices.rs`.
- Instance : `GET /instance/status`, `GET`/`PATCH /admin/instance-ai` et `rcord-cli admin instance-ai` remplacent les noms « compagnon » ; les anciens chemins répondent 404. `GET /official-bot` donne `{ user, online }` à tout compte connecté.
- Base : migration `0050`. Elle rend leur présence d’avant aux comptes encore absents, puis supprime `user_afk_mentions`, `user_afk` et `user_voice_stats`. Elle renomme les clés `companion_ai_*` en `instance_ai_*` (valeurs gardées) et remplace « compagnon » dans la description de l’application de Nex. La copie d’avant migration de `rcord-server` (`backups/pre-migration-0049-to-0050-*.db`) sert de source à `migrate-echo`.
- Nex : `migrate-echo` lit une sauvegarde d’avant J51d-2. Sur une base déjà migrée, il refuse (code 2) avec un message qui nomme la migration `0050` et `rcord-cli admin backup`, sans rien écrire. Les libellés « Compagnon » visibles deviennent « Absences et activité ». Un test vérifie qu’aucune commande racine ne reprend le nom d’une commande intégrée du client.
- Interface, commandes intégrées : `/status`, `/note`, `/password`, `/diagnostics`, `/shrug`, `/tableflip`, `/unflip`, `/me` et `/spoiler` (`natives.ts`, `nativeRun.ts`, `NativeDialog.svelte`). Elles portent l’icône de rcord et la mention « Intégrée à rcord » dans le menu `/`. Le choix fait dans le menu l’emporte ; sans choix, un nom intégré tapé en entier reste intégré.
- Interface, bot officiel :
  - entrée épinglée « Nex » dans les messages privés ;
  - badge **OFFICIEL** dans la liste des membres (à la place de BOT), le profil, l’en-tête de la conversation et les messages ;
  - bouton « Aide » (`/help`) dans l’en-tête de la conversation avec Nex ;
  - « Configurer Nex » (`/config voir`) dans le menu du serveur, pour qui gère le serveur ;
  - bandeau « Nex n’est pas joignable pour le moment », qui s’efface sans rechargement.
- Interface, reste : visite d’accueil refaite (rcord, Nex ou les commandes intégrées, réglages) et bulles d’explication des erreurs. L’IA locale se règle dans le Panneau Admin (« IA locale de l’instance »). Les données `rcord.echo.*` restées dans le navigateur sont effacées au premier lancement.
- Retirés du client : `companion.ts`, `echoRun.ts`, `echoMath.ts`, `echoFeed.ts`, `echoRecap.ts`, `echoTimerModel.ts`, `EchoFeed.svelte`, `EchoTimers.svelte`, `echo.svg`, ainsi que les tests d’Echo (`j33`, `j34_echo`, `j44_echo`, `j51d_echo_defects`). Les horodatages de J34 sont gardés dans `j34_timestamps.test.ts`.
- SDK TypeScript et Python : code `40069` (`RECAP_ENCRYPTED`) retiré des tables `ErrorCodes`, noté dans leurs `CHANGELOG.md`.
- Documentation : `docs/protocol/rest-api.md` et `gateway.md`, `docs/guide-admin.md` (section 19 : `RCORD_OFFICIAL_BOT_PROVISION=0`, `rcord-cli admin backup` sous systemd, retrait des tables d’Echo), `bots/nex-rcord/README.md`, `docs/etat/03` à `07`, `docs/audit-securite.md`, `SECURITY.md`.

## Défauts trouvés et corrigés pendant le jalon

- Badge **OFFICIEL** rogné et puces visibles dans les listes des messages privés : la liste n’avait pas de remise à zéro (`list-style`, marges).
- Liste des membres : BOT et OFFICIEL côte à côte tronquaient le nom de Nex. Seul OFFICIEL reste pour le bot officiel.
- Téléphone (390×844) : le badge long de l’en-tête de la conversation coupait le nom. Le badge est réduit à son bouclier, avec un nom accessible gardé.
- Téléphone : le texte d’attente du compositeur passait sur deux lignes. Il est raccourci, car Chrome ne met pas de points de suspension au texte d’attente d’un `textarea`.
- `/diagnostics` affichait l’état brut du gateway (`online`). Il est maintenant traduit : « temps réel connecté », « en cours de connexion », « déconnecté ».
- Fenêtres de `/diagnostics` et `/password` sur téléphone : axe signalait `scrollable-region-focusable`. L’action `scrollFocus` rend la zone focalisable seulement quand elle déborde.
- Entrée épinglée de Nex : axe signalait `label-content-name-mismatch`, car l’`aria-label` différait du texte visible. Il est retiré.
- « Compagnon » restait visible dans les textes de Nex et dans la description de son application. Les locales sont renommées et la migration `0050` corrige la description.
- Code `40069` encore déclaré dans les deux SDK : le test de parité ne vérifie que le sens protocole vers SDK. Trouvé par une recherche par identifiant après le premier commit, retiré.
- « Configurer Nex » restait proposé sur un serveur dont Nex avait été expulsé, et finissait en bulle d’erreur. L’entrée ne s’affiche plus que si Nex est dans la liste des membres. Vérifié dans Chrome : entrée visible, retirée en direct après l’expulsion, absente après F5, zéro erreur de console (8 sur 8).

## Choix à valider

1. Sans choix dans le menu `/`, une commande intégrée tapée en entier l’emporte sur une application homonyme. Un choix dans le menu fait foi.
2. `/note` est refusé dans une conversation secrète : il enverrait au serveur, en clair, un texte tapé dans une conversation chiffrée.
3. Les anciens chemins (`/companion/status`, `/admin/companion-ai`, `rcord-cli admin companion-ai`) répondent 404, sans alias de compatibilité.
4. La migration `0050` supprime les tables d’Echo sans attendre l’import dans Nex. La seule copie est la sauvegarde automatique d’avant migration, ou une sauvegarde prise avant la mise à jour.
5. Les minuteurs et taux de change restés dans le navigateur sont effacés au premier lancement, sans import ; ils se recréent par `/timer` et `/rate definir`.
6. Pour le bot officiel, OFFICIEL remplace BOT dans la liste des membres. Sur téléphone, l’en-tête de la conversation le réduit à son bouclier.
7. « Configurer Nex » n’apparaît qu’à qui a « Gérer le serveur », et seulement quand Nex est membre du serveur. La commande part dans le salon textuel ouvert, avec une réponse visible par vous seul.
8. `/diagnostics` reprend la partie client de l’ancien `/ping` d’Echo (latences de l’API, du gateway et de la voix) ; Nex garde `/ping`.
9. Les noms internes de Nex (`core/companion.py`, clés `companion.*`, tables `companion_*` de `nex.db`) sont gardés. Les renommer demanderait une migration de `nex.db` sans gain visible ; seuls les libellés affichés changent.
10. La CI garde Pyright `1.1.408`. La version 1.1.414 signale trois `reportDeprecated` dans des fichiers de Nex non touchés ; ils sont repris en section 11.

## Fiche de parité marquée

Lignes et marques dans `docs/parite/commandes-natives.md` et dans la section 8 de `docs/parite/echo-vers-nex.md`. Lignes « non fait », reprises en section 11 d’`ETAT_PROJET.md` pour J51e :

- `/recap non-lus` et le résumé local dans un MP ou un groupe entre personnes : Nex ne lit pas ces conversations.
- Commandes de Nex (`/calc`, `/timer`…) dans un MP ou un groupe entre personnes et dans une conversation secrète : Nex n’y est pas.
- Une réponse éphémère qui resterait affichée après un changement de salon ou de conversation. Dans rcord, elle disparaît dès que vous quittez la liste, dans les salons comme dans les MP ; ce comportement est antérieur à J51d-2.

## Incidents

- Base de développement : un `rcord-cli admin backup` lancé sans `DATABASE_URL` a ouvert `data/rcord.db` et l’a migrée de `0048` à `0050`. Elle a été restaurée depuis `data/backups/pre-migration-0048-to-0050-*.db`, et la copie migrée a été déplacée hors du dépôt. Une copie d’avant migration reste dans `data/backups/`, qui est ignoré par git. Leçon reprise dans le guide et les recettes : toujours poser `DATABASE_URL`, et prendre la sauvegarde avec le binaire d’avant la mise à jour.
- `src/lib/onboarding.ts` (accueil de serveur, J48) a été écrasé par erreur par la nouvelle visite d’accueil. Il a été restauré par `git checkout`, et la visite est rangée dans `welcomeTour.ts`.

## Tests

- Rust : `fmt` et `clippy --workspace --all-targets` propres. `--lib` : `rcord-proto` 206, `rcord-db` 214 (dont `j51d2_tests` 3, repassés après la correction de la description), `rcord-cli` 6, `rcord-server` 337.
- Rust, e2e : `e2e_j51d_official_bot` 12 (avec les 404 des anciens chemins), `e2e_security_hardening` 10, `e2e_system_account` 5, `e2e_j34_system_v2` 5, `e2e_j50_bot_api_v3` 10.
- Nex : 651 tests (2 sautés), dont le test réel de `migrate-echo` refusé sur la base en service. Pyright `1.1.408` : 0 erreur pour Nex et le SDK, sous Windows et en `--pythonplatform Linux`. SDK Python : 45.
- SDK TypeScript : `tsc` 0, 31 tests unitaires. Tests réels (`npm run test:live`) : 51 sur 54. Les 3 échecs sont R5 de `j50b.live.test.ts` (« deux serveurs jouent en même temps », TS et Python) et ses deux parents. Ce test est instable sous Windows et n’est pas dû au jalon : contre le binaire du commit précédent (`ddaf3d8`, construit dans un arbre de travail temporaire), il échoue aussi (2 sur 6 ; 5 sur 6 avec le nouveau binaire) ; aucune ligne touchée ne concerne la voix. Les tests réels ne tournent pas en CI.
- Interface : `tsc` 0, `svelte-check --fail-on-warnings` 0 sur 492 fichiers, `npm test` 342 sur 342, paquet de démarrage 483,94 kB.
- Scénario Chrome sans tête, 70 sur 70, contre un vrai `rcord-server` qui lance Nex :
  - visite d’accueil, entrée épinglée, `/help` mis à jour sur place ;
  - les neuf commandes intégrées, `/diagnostics` avec axe, « Configurer Nex » ;
  - profil et liste des membres ;
  - six thèmes à 1440×900 (contraste et débordement), puis F5 ;
  - téléphone 390×844 ;
  - Nex arrêté puis revenu sans F5 ;
  - instance sans bot désigné ;
  - zéro erreur de console.
- Scénario Chrome court, 8 sur 8 : « Configurer Nex » visible, retiré en direct après l’expulsion de Nex, absent après F5, Nex non revenu, zéro erreur de console.

- CI : CI run `47565604290` **verte** sur `ce16a5b` : `rust` 1 173 tests passés, 1 ignoré (moins qu’en J51d-1 : tests d’Echo retirés), 36G libres en fin de job ; `sdk` : SDK TypeScript 31 (1 sauté, ffmpeg), SDK Python 45 (7 sautés), Nex 651 tests sous Linux (14 sautés, dont les tests réels), `test_png` 14 avec Pillow, Pyright 0 erreur, extraits de la documentation développeur 11 ; `deny` ×2.

## Non essayé en conditions réelles

Rien n’a été essayé à la main :

- la mise à jour d’une vraie instance avec des absences en cours, puis `migrate-echo` depuis la copie d’avant migration ;
- le Pi sous systemd ;
- le client de bureau `rcord.exe` ;
- un vrai téléphone ;
- l’IA locale avec un vrai moteur.

## Initiatives

- « Configurer Nex » dans le menu du serveur. Problème résolu : `/config voir` n’existe pas en MP. Désactivation : retirer `officialName` de `GuildMenu`.
- Action `scrollFocus` (`lib/a11y.ts`). Problème résolu : les zones défilantes des fenêtres doivent être joignables au clavier. Elle ne change rien quand la zone ne déborde pas.
- Libellés de l’état du gateway traduits dans `/diagnostics`.
- Renommage « compagnon » en « instance » des routes, du CLI et des clés de l’IA locale. Problème résolu : le nettoyage complet demandé par le jalon.
