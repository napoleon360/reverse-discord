# Fiche de parité : réponses éphémères conservées, diagnostics de Nex et IA externe (J51e-2)

Fiche du jalon J51e-2 (6 décembre 2026), complément de `docs/parite/j51e-mise-a-niveau-nex.md`. Rien n’a été essayé par un humain : chaque ligne est vérifiée par un test automatique ou par le scénario Chrome sans tête décrit dans `docs/etat/07-recettes.md`.

Chaque ligne est marquée **identique** (comme Discord), **adapté à rcord** (écart voulu, avec la raison) ou **non fait** (avec la raison, reprise en section 11 d’`ETAT_PROJET.md`).

## Sources consultées (6 décembre 2026)

- Discord, « Ephemeral Messages FAQ » : <https://support-apps.discord.com/hc/en-us/articles/26501839512855-Ephemeral-Messages-FAQ>
- Discord, documentation développeur, « Receiving and Responding » (drapeau `EPHEMERAL`, jeton d’interaction valable 15 minutes, modification de la réponse d’origine) : <https://docs.discord.com/developers/interactions/receiving-and-responding>
- Discord, demande de la communauté « Sync Ephemeral Message Dismissal Across Platforms » (l’état d’un message éphémère n’est pas synchronisé entre appareils) : <https://support.discord.com/hc/en-us/community/posts/1500001233762-Sync-Ephemeral-Message-Dismissal-Across-Platforms>
- Discord, « Permissions » (Gérer les salons, Gérer les rôles, Déplacer des membres) : <https://docs.discord.com/developers/topics/permissions>
- Anthropic, « OpenAI SDK compatibility » (point d’accès `https://api.anthropic.com/v1/chat/completions`, en-tête `Authorization`, champs acceptés) : <https://platform.claude.com/docs/en/api/openai-sdk>

## 1. Réponses éphémères (client)

Sur Discord, un message éphémère n’est vu que par la personne qui a lancé la commande, n’est pas gardé par le serveur comme un message du salon, reste affiché quand on change de salon puis qu’on revient, et disparaît quand on clique « Dismiss message », au redémarrage du client ou après un certain temps. Il n’est pas synchronisé entre appareils.

| # | Point de Discord | rcord (J51e-2) | Marque |
|---|---|---|---|
| P1 | Visible par son seul destinataire, mention « Vous seul(e) pouvez voir ce message » | inchangé depuis J51a : le serveur ne l’envoie qu’à la session concernée | **identique** |
| P2 | Reste affiché après un aller-retour vers un autre salon ou un MP | gardé en mémoire du client par salon et par MP (`apps/desktop/ui/src/lib/ephemerals.ts`, carnets `channelEphemerals` et `dmEphemerals` de l’état), retissé à sa place d’après son identifiant à chaque ouverture, pagination et saut | **identique** |
| P3 | « Ignorer ce message » le retire pour de bon | le bouton retire le message de l’écran et du carnet (`dismissEphemeral`) ; il ne revient pas après un aller-retour | **identique** |
| P4 | Disparaît au rechargement ou au redémarrage du client | rien n’est écrit dans `localStorage`, `sessionStorage`, IndexedDB ni dans la base du serveur : F5 vide le carnet | **identique** |
| P5 | Disparaît à la déconnexion et au changement de compte | carnet vidé par `initialState()` à la déconnexion et par `startSession` quand le compte change | **identique** |
| P6 | Non synchronisé entre appareils ou onglets | le carnet vit dans la mémoire d’un onglet | **identique** |
| P7 | Boutons, menus et mises à jour sur place toujours utilisables après l’aller-retour | les interactions partent avec l’identifiant du message gardé ; une mise à jour reçue pendant qu’on est ailleurs est appliquée au carnet (`patchEphemeral`) | **identique** |
| P8 | N’ouvre ni non-lu ni notification | inchangé : un éphémère ne compte dans aucun compteur ; il ne sert jamais de curseur de pagination (`withoutEphemerals`) | **identique** |
| P9 | Disparaît « après un certain temps », non chiffré par Discord ; le jeton d’interaction vaut 15 minutes | le client ne retire rien de lui-même, mais le serveur ne garde un éphémère que 900 s (`EPHEMERAL_KEEP_SECS`) : un clic plus tardif reçoit « Ce message n’est plus disponible, relancez la commande. » | **adapté à rcord** : le message reste lisible, la durée de vie de l’interaction est celle du serveur, inchangée dans ce jalon |
| P10 | Pas de plafond annoncé | 50 éphémères par conversation et 200 en tout ; au-delà, les plus anciens sont oubliés d’abord | **adapté à rcord** : borne de mémoire demandée par le jalon |
| P11 | Suppression du salon, départ du serveur, fermeture du MP | le carnet de la conversation est purgé (`dropChannel`, `forgetGuild`, `DM_DELETE`) | **identique** |
| P12 | Éphémères dans un fil | **non fait** : rcord n’affiche pas de commandes de robot dans une vue de fil séparée ; rien à conserver | **non fait** (sans objet aujourd’hui) |
| P13 | Mobile | même comportement à 390×844 dans un salon (scénario Chrome) ; l’application mobile native n’existe pas | **identique** dans le client web |
| P14 | Message privé avec une application | même carnet pour les MP : `/help` dans le MP avec Nex, aller-retour vers un serveur, menu de la réponse, « Ignorer ce message » (scénario Chrome, 1440×900) | **identique** |

## 2. Vocaux temporaires : permissions de Nex

Discord n’a pas de vocaux temporaires intégrés ; la référence est le modèle de permissions des robots.

| # | Point | rcord (J51e-2) | Marque |
|---|---|---|---|
| V1 | Un robot ne reçoit que les permissions que le serveur lui accorde | le rôle de départ du bot officiel reste minimal (voir, écrire, joindre des fichiers, réagir) ; rien n’est élargi | **identique** |
| V2 | `MANAGE_CHANNELS` (gérer et modifier les salons), `MANAGE_ROLES` (gérer et modifier les rôles), `MOVE_MEMBERS` (déplacer des membres entre salons vocaux) | mêmes trois bits, contrôlés sur le serveur puis sur le hub et sa catégorie dès qu’un salon hub est réglé ; rien n’est demandé sans hub | **adapté à rcord** : le bit `MANAGE_ROLES` y est libellé « Gérer les permissions » (il porte les surcharges des salons), et c’est ce libellé que Nex affiche |
| V3 | Un 403 de l’API n’est vu que par le robot | `/config diagnostic` et la rubrique nomment les permissions manquantes et où les accorder ; un 403 à la création prévient le membre par MP, le salon du journal du staff (une fois par heure et par serveur) et le journal de Nex | **adapté à rcord** : pas d’équivalent sur Discord, c’est un service de Nex |

## 3. Chaîne média et `/ask`

Sans équivalent sur Discord (fonctions du robot). Lignes tenues pour la définition de fini.

| # | Point | rcord (J51e-2) | Marque |
|---|---|---|---|
| M1 | Dépendances de Nex | installées et tenues à jour par `run-local.ps1` (via `run-nex.ps1`) et par `install-pi.sh` ; hors ligne, un environnement complet démarre | **adapté à rcord** |
| M2 | État des outils | `/config diagnostic`, champ « Chaîne média et outils » : `yt-dlp`, ffmpeg, `Pillow`, `tzdata` avec leur version, moteur JavaScript actif, absent ou désactivé (Pi) ; `python -m nex_rcord doctor` hors de rcord | **adapté à rcord** |
| M3 | Échecs de `/music play` et `/music search` | cause et remède en français et en anglais (ffmpeg, `yt-dlp` absent ou dépassé, moteur JavaScript), jamais de trace brute | **adapté à rcord** |
| A1 | `/ask` | IA locale ou privée par défaut ; fournisseur externe compatible OpenAI seulement sur réglage de l’administrateur (`NEX_AI_EXTERNAL_URL`, `_MODEL`, `_KEY` ou `_KEY_FILE`), `https://` vérifié, adresses publiques seulement, adresse épinglée, 30 s, 64 Kio, clé jamais affichée ni journalisée ; la réponse dit que la question a quitté l’instance | **adapté à rcord** : auto-hébergement et vie privée |
| A2 | `/recap ia` | reste local : les messages d’un salon ne partent jamais chez un fournisseur | **adapté à rcord** : vie privée |
| A3 | Essai contre un vrai fournisseur (OpenAI, Mistral, Anthropic) | **non fait** : aucune clé de fournisseur dans ce jalon ; tests contre un faux serveur local | **non fait**, repris en section 11 |

## Ce qui n’a pas été essayé

- Aucun essai humain. Le carnet des MP a été parcouru dans Chrome en 1440×900 seulement, pas à 390×844 ; un groupe de MP n’a pas été essayé.
- L’installation de Nex par `install-pi.sh` n’a jamais tourné sur un Pi (vérification de syntaxe et répétition sur un dossier de test).
- L’IA externe n’a jamais appelé un vrai fournisseur.
