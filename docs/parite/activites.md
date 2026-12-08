# Parité Discord — Activités et Embedded App SDK (J52)

Fiche de référence construite avant le code, à partir de la documentation officielle. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `https://docs.discord.com/developers/activities/overview` et `https://docs.discord.com/developers/platform/activities` (résumés de recherche).
- `https://docs.discord.com/developers/activities/how-activities-work` (lu en entier).
- `https://docs.discord.com/developers/developer-tools/embedded-app-sdk` (lu en entier).
- `https://docs.discord.com/developers/activities/development-guides/multiplayer-experience` (lu en entier).
- `https://docs.discord.com/developers/activities/development-guides/user-actions` (lu en entier).
- `https://docs.discord.com/developers/activities/development-guides/networking` (lu en entier).
- `https://docs.discord.com/developers/activities/development-guides/mobile` (lu en entier).
- `https://support-apps.discord.com/hc/en-us/articles/26593412574359-How-to-Use-Apps` et `https://support-dev.discord.com/hc/en-us/articles/21692628851351-Unverified-Activity-Safety` : réponse 403 à la lecture directe ; seuls les extraits rendus par la recherche ont été utilisés (permission « Utiliser les Activités », lancement pendant un appel, limite de 25 membres pour une Activité non vérifiée).

## 1. Points d’entrée

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Lanceur d’applications (App Launcher) ouvert depuis un salon vocal, un salon texte, un MP ou un groupe | `ActivityLauncherModal`, ouvert depuis la barre vocale, le « + » du compositeur et le panneau Activités | identique |
| 1.2 | Bouton fusée du panneau vocal | bouton « Activités » de la barre vocale compacte et du dock | identique |
| 1.3 | Commande d’entrée `Launch` (PRIMARY_ENTRY_POINT) dans le lanceur | aucune commande slash : le lanceur liste le catalogue (`GET /activities/catalog`) | adapté à rcord : le catalogue est une route propre, les commandes restent celles des robots |
| 1.4 | Lancement en réponse à une interaction (`LAUNCH_ACTIVITY`, type 12) | absent | non fait : hors du jalon, à étudier avec J75 |
| 1.5 | Message de suivi posté dans le salon au lancement, avec bouton « Rejoindre » | carte d’invitation interactive : message de l’hôte portant `rcord://activity/<session_id>`, boutons « Rejoindre l’activité » et « Regarder » | adapté à rcord : rôle spectateur en plus |
| 1.6 | `openInviteDialog` (inviter dans le salon) | bouton « Inviter » du bandeau : reposte la carte dans le salon | adapté à rcord : la carte remplace la fenêtre d’invitation de salon |
| 1.7 | `shareLink` (lien vers l’activité, `custom_id`) | le lien `rcord://activity/<session_id>` se copie et se colle dans tout salon | adapté à rcord : pas de `custom_id` |

## 2. Instances et participants

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | Une instance par lancement dans un salon ; `instanceId` partagé par ceux qui rejoignent | `ActivitySession` : `session_id`, `activity_id`, `channel_id`, `guild_id` facultatif | identique |
| 2.2 | L’instance finit quand tous les participants sont partis ; identifiant jamais réutilisé | session close au départ du dernier participant, à la clôture par l’hôte ou un modérateur, ou après la grâce de 30 s | adapté à rcord : hôte explicite et grâce de reconnexion |
| 2.3 | `getActivityInstanceConnectedParticipants` et `ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE` | `participants` du snapshot, `ACTIVITY_SESSION_UPDATE`, `getContext()` et `onEvent` du SDK | identique |
| 2.4 | Pas de notion d’hôte ni de rôle | `host_id`, rôles `player` et `spectator`, `max_players`, drapeau `ready`, états `lobby`, `playing`, `finished` | adapté à rcord : socle des mini-jeux natifs (J53) |
| 2.5 | Pas d’état partagé fourni (l’application apporte son serveur) | état partagé borné publié par l’hôte (`ACTIVITY_STATE_PATCH`) et actions relayées (`ACTIVITY_ACTION`) | adapté à rcord : auto-hébergement, une application sans serveur reste multijoueur |
| 2.6 | Validation d’instance par `GET /applications/{id}/activity-instances/{instance_id}` (jeton de robot) | échange du code éphémère : `POST /activities/codes/exchange` (jeton de robot) rend la session, le salon et l’identité | adapté à rcord : une seule route couvre l’identité et l’instance |
| 2.7 | En vocal, il faut être dans le même salon vocal pour rejoindre | identique : rejoindre une session de salon vocal exige d’y être connecté ; la quitter évince | identique |

## 3. Permissions et modération

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Permission « Utiliser les Activités » par rôle, salon ou catégorie, accordée à tous par défaut | `VIEW_CHANNEL` + `CONNECT` (vocal) ou `SEND_MESSAGES` (texte), puis `require_participation` | adapté à rcord : pas de bit dédié, les droits du salon font foi |
| 3.2 | « Utiliser des applications externes » pour les applications installées par l’utilisateur | sans objet : une application embarquée est approuvée par l’administrateur de l’instance | adapté à rcord : auto-hébergement |
| 3.3 | Activité non vérifiée : écran d’avertissement, serveurs de moins de 25 membres | application désactivée tant que l’administrateur ne l’a pas approuvée ; origine vérifiée affichée dans le bandeau | adapté à rcord : approbation préalable plutôt qu’avertissement |
| 3.4 | Un membre expulsé, banni ou en timeout perd l’accès | éviction immédiate (expulsion, bannissement, exclusion temporaire, blocage en MP, perte de `VIEW_CHANNEL`, sortie du salon vocal) | identique |
| 3.5 | Une activité à la fois par salon vocal | identique, remplacement confirmé par l’hôte ou un modérateur `MANAGE_CHANNELS` | identique |
| 3.6 | Les modérateurs ne ferment pas l’activité d’autrui | `DELETE /activities/{session_id}` ouvert à l’hôte et à `MANAGE_CHANNELS` | adapté à rcord : modération du salon |

## 4. Embedded App SDK

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Application web dans une iframe, protocole `postMessage` | `EmbeddedActivityFrame`, iframe `sandbox="allow-scripts allow-forms allow-pointer-lock"` | identique |
| 4.2 | Hébergement derrière le proxy `<client_id>.discordsays.com`, CSP limitée au proxy | aucune passerelle : `frame-src` reçoit l’origine `https://` exacte de chaque application approuvée | adapté à rcord : pas de proxy central en auto-hébergement |
| 4.3 | `frame_id`, `instance_id`, `channel_id` en paramètres d’URL | jeton de pont de 256 bits dans le fragment `#`, contexte rendu par `getContext()` | adapté à rcord : rien dans la query ni dans les en-têtes |
| 4.4 | `ready()` | `ready()` | identique |
| 4.5 | `authorize` puis échange du code par le serveur de l’application, puis `authenticate` | `authorize()` rend un code éphémère à usage unique (60 s) ; le serveur de l’application l’échange contre une assertion d’identité, sans jeton d’accès | adapté à rcord : portée restreinte, aucune API ouverte à l’application |
| 4.6 | Portées OAuth (`identify`, `guilds`, `rpc.*`…) | une seule portée implicite : identité du participant et session | adapté à rcord |
| 4.7 | `getChannel`, `getChannelPermissions` | `getContext()` : salon (identifiant, nom, type), participants (identifiant, pseudo, avatar, rôle) | adapté à rcord : jamais d’autre salon, serveur, MP, jeton ni clé E2EE |
| 4.8 | `subscribe` / `unsubscribe` | `onEvent(cb)` rend la fonction de désabonnement | adapté à rcord |
| 4.9 | `close(code, message)` | `requestLeave()` | adapté à rcord |
| 4.10 | `setActivity` (Rich Presence) | absent | non fait : la présence riche d’une activité embarquée attend J75 |
| 4.11 | `openExternalLink` avec fenêtre de confirmation | absent : `sandbox` sans `allow-popups` | non fait : à étudier avec J75 |
| 4.12 | `openShareMomentDialog`, `initiateImageUpload` | absents | non fait : aucun envoi de fichier depuis une application dans ce jalon |
| 4.13 | `startPurchase`, `getSkus`, `getEntitlements` | absents | adapté à rcord : aucune monétisation |
| 4.14 | `getRelationships`, `RELATIONSHIP_UPDATE` | absents | adapté à rcord : vie privée, la liste d’amis ne sort pas |
| 4.15 | `VOICE_STATE_UPDATE`, `SPEAKING_START`, `SPEAKING_STOP` | absents | non fait : aucun état vocal exposé dans ce jalon |
| 4.16 | `userSettingsGetLocale` | `locale` dans le contexte | adapté à rcord |
| 4.17 | `captureLog`, `encourageHardwareAcceleration`, `getPlatformBehaviors` | absents | non fait : sans objet tant qu’aucune application réelle n’existe |
| 4.18 | Limite de débit côté client (`RATELIMITED`) | 20 actions par seconde et 16 Kio par participant côté serveur, limitation côté hôte dans le pont | identique |

## 5. Affichage

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | Modes `FOCUSED`, `PIP`, `GRID` et `ACTIVITY_LAYOUT_MODE_UPDATE` | `ActivityStageShell` : scène, mode réduit (PiP) et plein écran ; événement `layout` vers l’application | adapté à rcord : pas de grille, la scène vidéo est distincte |
| 5.2 | PiP interactif sur option (`setConfig`) | le mode réduit reste interactif | adapté à rcord |
| 5.3 | Verrou d’orientation, zones sûres, état thermique sur mobile | scène pleine largeur en `390×844`, bandeau replié | non fait : verrou d’orientation et état thermique (pas de client mobile natif) |
| 5.4 | Badge d’activité sur le salon vocal | badge « Activité en cours » sur le salon (résumé en portée salon) | identique |
| 5.5 | Nom de l’application et éditeur affichés | titre et origine vérifiée de l’application dans le bandeau | identique |

## 6. Limites et états

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Nombre de participants fixé par l’application | `max_players` par activité (1 à 25), spectateurs jusqu’à 50 | adapté à rcord |
| 6.2 | Reconnexion : l’utilisateur relance l’activité | `RESUME` renvoie le snapshot ; grâce de 30 s pendant laquelle l’hôte déconnecté garde son rôle, transfert seulement à l’expiration ou au départ volontaire (J55-HS-b) | adapté à rcord : mieux que la référence |
| 6.3 | États vide, erreur, chargement | lanceur (chargement, vide, erreur, hors ligne), carte (session close), scène (application révoquée, origine non approuvée, bureau) | identique |
| 6.4 | Activités sur bureau, web et mobile | activités natives partout ; applications tierces dans le client web seulement, message clair dans `rcord.exe` | adapté à rcord : CSP du bureau figée à la compilation |
| 6.5 | Pas d’activité dans une conversation chiffrée (sans objet chez Discord) | refus dans une conversation secrète | adapté à rcord |

## 7. Interactions avec le reste

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | Présence « Joue à … » pendant une activité | absent | non fait : présence d’activité reportée (J53) |
| 7.2 | Activités dans les notifications et la recherche | la carte est un message : elle suit la recherche, les non-lus et les épingles ; son lien s’affiche « Invitation à une activité » dans les aperçus | adapté à rcord |
| 7.3 | Mode streamer | l’origine de l’application reste affichée, aucun identifiant personnel dans le bandeau | identique |
| 7.4 | Accessibilité | fenêtres en `role="dialog"`, piège de focus, `Échap`, `axe-core` sans violation | identique |
| 7.5 | Robots | les événements d’activité ne sont jamais envoyés aux robots (`EventGate::Never`) | adapté à rcord |
