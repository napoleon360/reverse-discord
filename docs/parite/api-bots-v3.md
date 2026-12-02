# Fiche de parité Discord : API des robots v3 (J50a)

Fiche écrite avant le code, d’après la documentation officielle de Discord, puis cochée à la fin du jalon (2 décembre 2026). Chaque ligne porte une marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées (2 décembre 2026)

- Application Commands : https://docs.discord.com/developers/interactions/application-commands
- Receiving and Responding to Interactions : https://docs.discord.com/developers/interactions/receiving-and-responding
- Command Permissions : https://support-apps.discord.com/hc/en-us/articles/26501869403159-Command-Permissions
- Change Log (plafond des menus contextuels porté de 5 à 15) : https://docs.discord.com/developers/change-log
- Permissions : https://docs.discord.com/developers/topics/permissions
- Channels Resource (Edit Channel Permissions, Delete Channel Permission, Bulk Delete) : https://docs.discord.com/developers/resources/channel
- Message Resource (envoi de fichiers, `payload_json`, `files[n]`, `attachment://`, suppression groupée) : https://docs.discord.com/developers/resources/message
- API Reference (Uploading Files) : https://docs.discord.com/developers/reference
- User Resource (Create DM) : https://docs.discord.com/developers/resources/user
- Guild Resource (Modify Guild Member, `communication_disabled_until`) : https://discord.com/developers/docs/resources/guild
- Audit Logs Resource (`GET /guilds/{id}/audit-logs`, `X-Audit-Log-Reason`) : https://discord.com/developers/docs/resources/audit-log
- Time Out (préréglages 60 s, 5 min, 10 min, 1 h, 1 jour, 1 semaine ; 28 jours par l’API) : https://support.discord.com/hc/en-us/community/posts/11768111475095-Expanding-timeout-functionality

## 1. Menus contextuels d’application

- [x] Types de commande `CHAT_INPUT` (1), `USER` (2), `MESSAGE` (3), champ `type` de la commande, 1 par défaut. — **identique**.
- [x] Nom de 1 à 32 caractères pour `USER` et `MESSAGE`, espaces et majuscules admis ; ni description ni options. — **identique** (refus 400 d’une description ou d’options, Discord les ignore ou les refuse selon le champ).
- [x] Unicité du nom par type (une commande slash et un menu peuvent partager un nom). — **identique**.
- [x] Plafond par type et par portée (globale, et par serveur) : Discord 15 `USER` et 15 `MESSAGE` ; consigne : 5 et 5, refus 400 avec code dédié. — **adapté à rcord** : 5 et 5 par portée, fixé par la consigne J50a (Discord est passé à 15) ; code `40105`.
- [x] Les menus contextuels ne comptent pas dans les 100 (Discord) / 50 (rcord) commandes slash. — **identique** (plafond slash rcord de 50, inchangé).
- [x] `default_member_permissions` : un membre sans la permission ne voit pas la commande et ne peut pas la lancer. — **identique** pour les bits et pour `0` (réservée aux administrateurs) ; **adapté à rcord** : comparé aux permissions du membre au niveau du serveur, sans réglage de commande par serveur (Intégrations).
- [x] `INTERACTION_CREATE` : `data.type`, `data.target_id`, `data.resolved.users` et `resolved.members` (menu `USER`), `resolved.messages` avec auteur et pièces jointes (menu `MESSAGE`). — **adapté à rcord** : `data.type` vaut `"user_command"` ou `"message_command"` (discriminant textuel du protocole rcord, le type numérique est dans l’objet commande) ; `resolved` identique ; `members[].permissions` en nombre.
- [x] Réponses : message, éphémère, différée, suivis, modale (5 champs texte au plus) ; une soumission de modale ne peut pas ouvrir de modale. — **identique**.
- [x] Réponse initiale exigée en 3 secondes, sinon « L’application n’a pas répondu » ; jeton valable 15 minutes pour les suivis. — **identique** pour les menus (3 s, 15 min) ; les commandes slash gardent 5 s (choix J31 conservé).
- [x] Interface : sous-menu *Applications* du clic droit d’un message et d’un membre (liste des membres, popover, tuile vocale) et de l’appui long sur mobile. — **identique** : vérifié dans Chrome sur la liste des membres, l’auteur d’un message, la carte de profil et la tuile vocale ; l’appui long passe par l’événement `contextmenu` du navigateur (Safari iOS ne l’émet pas, non essayé sur un vrai téléphone).
- [x] Commandes triées par application puis par nom ; sous-menu masqué s’il est vide ; navigation au clavier. — **identique** ; le sous-menu de J40 (commandes slash à option membre) est remplacé par les vrais menus `USER`.
- [x] États : chargement de la liste, application hors ligne, salon invisible pour l’application, pas de réponse. — **identique** (liste chargée à l’ouverture du menu, messages d’erreur en toast, « n’a pas répondu à temps (3 secondes) »).

## 2. Fichiers envoyés par les robots

- [x] `multipart/form-data` avec `payload_json` et des parties `files[n]` (nom de fichier dans `Content-Disposition`). — **identique**.
- [x] Routes : création de message, réponse d’interaction, suivi, modification de message. — **identique** (aussi la modification d’une réponse d’interaction) ; **non fait** pour les messages privés des robots (texte seul).
- [x] 10 fichiers au plus par message. — **identique** (`40110`).
- [x] Tableau `attachments` du `payload_json` : `id` (index `n`), `filename`, `description` (texte alternatif, 1 024 caractères), `spoiler`. — **identique**.
- [x] Embeds : `attachment://<nom>` pour `image` et `thumbnail` ; seules les images PNG, JPEG, GIF et WebP. — **adapté à rcord** : une référence vers un fichier absent ou non image est refusée (400 `40109`) au lieu d’être ignorée ; la pièce montrée dans un embed n’est pas affichée une seconde fois.
- [x] Modification : les fichiers fournis s’ajoutent ; `attachments` donne les fichiers à garder. — **identique**.
- [x] Mêmes contrôles qu’un humain : taille maximale, quota, type détecté par les octets, ré-encodage des images, nom de fichier assaini, URL signées. — **identique** aux règles rcord des envois humains (le total d’une requête est borné par la taille maximale de l’instance).
- [x] Débit d’envoi propre aux robots. — **adapté à rcord** : 60 fichiers par minute et par robot (valeur rcord, Discord ne publie pas la sienne).
- [x] Réponse éphémère avec fichiers. — **non fait** : une réponse éphémère n’est jamais stockée sur rcord, refus 400 `40111`.

## 3. Messages privés ouverts par un robot

- [x] `POST /users/@me/channels` `{ recipient_id }` : conversation existante ou créée. — **identique**.
- [x] Refus si aucun serveur commun, si le membre a bloqué le robot, si ses réglages de MP le ferment (403, un code par cause). — **adapté à rcord** : codes distincts `40106`, `40107`, `40108` (Discord renvoie un seul `50007`).
- [x] Débits : ouvertures de conversation (Discord : non publié, « trop de MP trop vite » bloqué), messages par conversation. — **adapté à rcord** : 5 ouvertures par minute et par robot, 1 message par seconde et par conversation (consigne).
- [x] Le membre voit qui a ouvert la conversation et peut bloquer le robot depuis elle. — **identique** (bandeau et bouton « Bloquer l’application » en deux temps).
- [x] Le membre peut répondre au robot ; le robot reçoit le message (`DIRECT_MESSAGES`). — **non fait** : la consigne ne couvre que l’ouverture par le robot ; un membre reste refusé (`40048`), le compositeur est désactivé avec une explication.

## 4. Surcharges de permissions par salon

- [x] `PUT /channels/{id}/permissions/{target_id}` `{ type: 0 rôle | 1 membre, allow, deny }`, `DELETE` sur la même route ; `permission_overwrites` dans l’objet salon. — **identique**.
- [x] Droit requis : `MANAGE_ROLES` dans ce salon (« Gérer les permissions »). — **identique** ; la gestion des rôles du serveur reste sous `MANAGE_GUILD` (choix rcord antérieur).
- [x] On n’accorde ni ne refuse que des permissions détenues dans le serveur ou la catégorie parente, ou (exception de Discord) quand on tient `MANAGE_ROLES` par une surcharge du salon. — **adapté à rcord** depuis J50b : un bit compte s’il est détenu dans le salon, dans sa catégorie ou au niveau du serveur (union ; J50a ne regardait que le salon, si bien qu’un robot qui verrouillait @everyone ne pouvait plus déverrouiller, voir `sdk-0.3.md`) ; seuls les bits **modifiés** sont contrôlés (règle J47d).
- [x] Accorder `MANAGE_ROLES` dans une surcharge exige `ADMINISTRATOR`. — **adapté à rcord** : le refuser l’exige aussi (Discord admet aussi qui a `MANAGE_ROLES` en surcharge du salon).
- [x] Hiérarchie : pas de surcharge d’un rôle placé au-dessus de son rôle le plus haut. — **identique** à la consigne (strictement au-dessus ; `@everyone` toujours modifiable).
- [x] Effets immédiats : recalcul, `CHANNEL_UPDATE`, salon retiré chez qui perd `VIEW_CHANNEL`, déconnexion vocale de qui perd `CONNECT`. — **identique** : les salons invisibles ne sont plus listés (changement visible : avant J50a ils l’étaient, avec un cadenas).
- [x] Journal d’audit : création, modification, suppression de surcharge. — **identique**.
- [x] `X-Audit-Log-Reason` accepté. — **identique**.

## 5. Exclusions temporaires

- [x] Durée libre jusqu’à 28 jours (`communication_disabled_until`), `null` lève l’exclusion ; minimum rcord 10 secondes (consigne). — **adapté à rcord** : minimum de 10 secondes (consigne), `0` lève aussi.
- [x] `MODERATE_MEMBERS` requis ; refus sur le propriétaire, un administrateur, un membre de rang égal ou supérieur. — **identique**.
- [x] Préréglages de l’interface : 60 s, 5 min, 10 min, 1 h, 1 jour, 1 semaine, plus une durée personnalisée. — **adapté à rcord** : la durée personnalisée (Discord n’en propose pas dans l’interface) vient de la consigne.
- [x] Exclusions en cours conservées après la mise à jour. — **identique** (échéance stockée, aucune migration de données).

## 6. Journal d’audit pour les robots

- [x] `GET /guilds/{id}/audit-logs` avec `VIEW_AUDIT_LOG`. — **identique**.
- [x] Filtres `user_id`, `action_type`, `before`, `after`, `limit` (1 à 100, 50 par défaut) ; `after` rend du plus ancien au plus récent. — **adapté à rcord** : `action_type` textuel (protocole rcord), `actor_id` reste accepté.
- [x] `X-Audit-Log-Reason` (UTF-8 encodé en URL, 1 à 512 caractères) sur toutes les actions de modération et de gestion. — **identique** (accepté sur toute route ; une raison du corps reste prioritaire).
- [x] Rétention de 45 jours. — **adapté à rcord** : rétention rcord inchangée (purge de l’instance), hors consigne.

## 7. Vocal des robots sur plusieurs serveurs

- [x] Une connexion vocale par couple robot et serveur (Discord : une par serveur et par robot). — **identique**.
- [x] Plafond global configurable (`RCORD_BOT_VOICE_MAX`). — **adapté à rcord** : protection de `rcord-voice` sur un Pi, 16 par défaut.
- [x] Fermeture propre quand le robot quitte le serveur, en est retiré ou est déconnecté par un modérateur. — **identique**.

## 8. Inventaire pour J51

- [x] Suppression groupée : 2 à 100 messages, refus d’un message de plus de 14 jours. — 2 à 100 **identique** ; refus au-delà de 14 jours **non fait** (inventaire J51).
- [x] Liste des bannis paginée (`limit`, `before`, `after`). — **non fait** (inventaire J51).
- [x] `allowed_mentions` (`parse`, `users`, `roles`, `replied_user`) sur toutes les routes d’envoi. — **non fait** (inventaire J51).
- [x] Salons vocaux et catégories : création, modification, suppression (nom, parent, position, limite d’utilisateurs) par un robot, avec les permissions. — **identique** (routes ouvertes aux robots depuis J31, vérifiées).
