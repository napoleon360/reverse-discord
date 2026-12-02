# Fiche de parité : SDK des robots 0.3 (J50b)

Fiche du jalon J50b (2 décembre 2026). Les SDK `sdk/ts` et `sdk/python` exposent les primitives de l’API des robots v3 (J50a, fiche `api-bots-v3.md`). La référence fonctionnelle est Discord, telle que la servent ses bibliothèques officielles de fait, discord.js (TypeScript) et discord.py (Python) : chaque ligne compare la fonction du SDK rcord à celle de Discord et la marque **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées (2 décembre 2026)

- Channels Resource, Edit Channel Permissions (« Only permissions your bot has in the guild or parent channel (if applicable) can be allowed/denied (unless your bot has a MANAGE_ROLES overwrite in the channel) ») : https://docs.discord.com/developers/resources/channel
- Permissions : https://docs.discord.com/developers/topics/permissions
- Application Commands et Receiving and Responding to Interactions : https://docs.discord.com/developers/interactions/application-commands, https://docs.discord.com/developers/interactions/receiving-and-responding
- API Reference, Uploading Files et `X-Audit-Log-Reason` : https://docs.discord.com/developers/reference
- discord.js, menus contextuels (`ContextMenuCommandBuilder`, `targetUser`, `targetMember`, `targetMessage`) : https://discordjs.guide/legacy/interactions/context-menus, https://discord.js.org/docs/packages/builders/stable/ContextMenuCommandBuilder:Class
- discord.js, permissions de salon : https://discordjs.guide/legacy/popular-topics/permissions
- discord.py, référence des interactions (`app_commands.context_menu`, `InteractionResponse.defer`, `Interaction.followup`) : https://discordpy.readthedocs.io/en/v2.5.0/interactions/api.html
- Exclusion temporaire et raison au journal (support Discord) : https://support.discord.com/hc/en-us/articles/4413305239191
- Fiche J50a du dépôt : `docs/parite/api-bots-v3.md`.

## 1. Menus contextuels

- [x] Constructeur dédié (`ContextMenuCommandBuilder` de discord.js, `app_commands.ContextMenu` de discord.py) avec type `USER` ou `MESSAGE`, nom de 1 à 32 caractères, permissions par défaut. — **identique** (`ContextMenuCommandBuilder.user(…)`, `.message(…)`, `setDefaultMemberPermissions` / `default_member_permissions=`).
- [x] Enregistrement déclaratif : décorateur `@app_commands.context_menu` (discord.py), gestionnaire par nom (discord.js). — **adapté à rcord** : `@user_command` et `@message_command` (deux décorateurs au lieu d’un seul dont le type se déduit de l’annotation du paramètre, pour rester lisible sans introspection des annotations) ; méthodes `userCommand` et `messageCommand` du routeur en TypeScript.
- [x] Cible résolue typée : `targetUser`, `targetMember`, `targetMessage`. — **identique** ; le membre porte en plus `permissions` (celles de la cible dans le salon, données par le serveur J50a).
- [x] Pas d’options ni de sous-commandes, menus et commandes slash d’un même nom distincts. — **identique** (validation locale avant tout envoi).
- [x] Plafond : Discord 15 menus de chaque type. — **adapté à rcord** : 5 et 5 par portée (règle serveur J50a), vérifiés localement par `validateCommands`.

## 2. Interactions

- [x] `defer()` / `deferReply()` et réponse initiale exigée en 3 secondes. — **identique** pour les menus ; une commande slash garde 5 secondes sur rcord (choix J31).
- [x] Réponse différée automatique. — **adapté à rcord** : discord.js et discord.py laissent le développeur appeler `deferReply`/`defer` ; le SDK rcord ajoute `autoDefer` (une seconde avant l’échéance) car un robot sur un Pi ou derrière un tunnel dépasse vite les 3 secondes.
- [x] Suivis par le jeton de l’interaction, valable 15 minutes (`followUp`, webhook d’interaction). — **identique**.
- [x] Erreur explicite quand le jeton a expiré. — **adapté à rcord** : `InteractionExpiredError` est levée avant l’envoi (horloge locale) et pour un 404 d’une route à jeton ; discord.js et discord.py laissent remonter l’erreur HTTP « Unknown interaction » (10062).
- [x] `ModalBuilder` et modale ouverte depuis un menu contextuel. — **identique** (5 champs texte, existait en 0.2).

## 3. Fichiers

- [x] Paramètre `files` sur l’envoi, la réponse, le suivi et la modification, avec nom, description (texte alternatif) et spoiler ; `AttachmentBuilder` (discord.js) / `discord.File` (discord.py). — **identique** (chemin, octets ou flux ; `AttachmentBuilder` dans les deux SDK).
- [x] `multipart/form-data` avec `payload_json` et `files[n]`. — **identique** ; Python l’écrit à la main (bibliothèque standard), TypeScript passe par `FormData` et `Blob` natifs (Node 22 et plus).
- [x] `attachment://nom` dans un embed. — **identique** (`AttachmentBuilder.url`).
- [x] Modification : `attachments` liste les pièces à garder. — **identique** ; **adapté à rcord** : sans `attachments`, un fichier ajouté ne peut pas porter de description ni de spoiler (le serveur supprimerait sinon les pièces non citées), le SDK le refuse localement avec une explication.
- [x] Fichier dans une réponse éphémère. — **non fait** côté serveur (J50a, `40111`) : le SDK le refuse avant l’envoi (`EphemeralFilesError`) et remonte le `40111` du serveur sous la même classe.

## 4. Messages privés

- [x] `createDM()` / `user.send()` (discord.js), `create_dm()` / `member.send()` (discord.py). — **identique** (`openDm`, `sendDm`).
- [x] Refus : Discord renvoie un seul code (50007). — **adapté à rcord** : trois exceptions distinctes (`DmNoSharedGuildError`, `DmBlockedError`, `DmClosedError`), codes J50a `40106` à `40108`.
- [x] Fichiers et embeds dans un MP de robot. — **non fait** côté serveur (J50a, texte seul) : le SDK refuse localement tout autre contenu que du texte.

## 5. Surcharges de salon

- [x] `permissionOverwrites.edit/delete` (discord.js), `channel.set_permissions(target, overwrite=…, reason=…)` (discord.py) ; type rôle ou membre déduit de la cible. — **identique** (`setPermissions`, `removePermissions`, `permissionOverwrites`) ; un identifiant nu se résout par le cache (identifiant du serveur = @everyone, rôle connu = rôle, sinon membre).
- [x] Règle de Discord : on n’accorde ou ne refuse qu’une permission détenue dans le serveur ou la catégorie parente, sauf à tenir `MANAGE_ROLES` par une surcharge du salon. — **adapté à rcord** depuis J50b : un bit compte s’il est détenu dans le salon, sa catégorie ou le serveur. La règle J50a ne regardait que le salon lui-même, si bien qu’un robot qui refusait `SEND_MESSAGES` à @everyone ne pouvait plus jamais lever ce verrou (bug trouvé par le test de l’exemple documenté, corrigé dans `api/roles.rs`, test e2e `a_bot_lifts_the_lock_it_put_on_everyone_like_discord`, qui vérifie aussi un salon rangé et un délégué qui ne tient ses droits que par le salon). L’union garde tout ce que J50a permettait.
- [x] Constantes de permissions. — **identique** à `rcord-proto` (`MANAGE_ROLES` ajouté), vérifiées par un test qui relit `permissions.rs`.

## 6. Exclusions

- [x] `member.timeout(durée, raison)` (discord.js, discord.py), 28 jours au plus. — **identique** ; **adapté à rcord** : minimum 10 secondes (serveur J50a) et durée en texte (`10s`, `5m`, `2h`, `7d`, `1h30m`), refusée localement hors bornes.
- [x] Lever l’exclusion (`timeout(null)`, `edit(timed_out_until=None)`). — **identique** (`untimeout`, `timeout(…, null)` toujours accepté).

## 7. Journal d’audit

- [x] Itérateur asynchrone paginé (`guild.audit_logs(limit=, user=, action=, before=, after=)` de discord.py, `fetchAuditLogs` de discord.js). — **identique** dans les deux SDK (`auditLogs` / `audit_logs`, filtres `user`, `action`, `target`, `before`, `after`, `limit`, `pageSize`), chaque entrée avec son auteur résolu.
- [x] `reason` sur chaque action, envoyé dans `X-Audit-Log-Reason` (encodé en URL). — **identique** (512 caractères au plus, vérifiés localement).

## 8. Voix

- [x] Une connexion vocale par serveur (`guild.voice_client`), fermée quand le robot quitte le serveur. — **identique** (`voiceConnection(guildId)`, raison `guild_left`).
- [x] Reprise après coupure. — **adapté à rcord** : discord.py reprend la session vocale ; rcord redemande un ticket et la lecture se met en pause pendant ce temps puis reprend où elle en était (`interruptions`).

## 9. Erreurs

- [x] Exceptions typées (`DiscordAPIError` avec `code` en discord.js ; `Forbidden`, `NotFound`, `HTTPException` en discord.py). — **identique**, plus une sous-classe par code rcord utile et un texte qui explique chaque code (`codeName`, `serverMessage`).

## 10. Inventaire J50a (§ 8 de la consigne J50b)

- [x] Suppression groupée de 2 à 100 messages (`bulkDelete`). — **identique** ; refus des messages de plus de 14 jours **non fait** (serveur, inventaire J51).
- [x] Création, modification et suppression de salons vocaux et de catégories (nom, parent, position, limite d’utilisateurs). — **identique** (`createVoiceChannel`, `createCategory`, `editChannel`, `deleteChannel`).
- [x] Pagination de la liste des bannis, `allowed_mentions`. — **non fait** (serveur, inventaire J51 ; la consigne interdit de les anticiper).

## 11. Robots d’exemple (`/mod`, `/radio`)

- [x] Modération : permissions vérifiées avant l’action, hiérarchie (le modérateur ne vise pas plus haut que lui, le robot non plus), refus éphémères, raison au journal. — **identique** aux usages des robots de modération Discord (MEE6, DraftBot) ; la raison porte « (par modérateur) » car l’auteur de l’entrée est le robot.
- [x] Radio : un message clair par état, reprise d’un flux coupé, une lecture par serveur, arrêt fiable. — **identique** aux robots musicaux Discord ; **adapté à rcord** : stations Ogg Opus par HTTP (`RCORD_RADIO_STATIONS`), sans transcodage par défaut.
