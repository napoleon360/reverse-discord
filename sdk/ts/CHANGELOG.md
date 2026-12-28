# Journal des versions de rcord-bot (TypeScript)

## Non publié (jalons J51a-1, J51a-ui, J51d-2, J56, J61a, J61b, J63a, J62b, R2, S5 et J63b)

- Salons 18+ et médias sensibles (J63b) : `Channel.nsfw` et `UpdateChannel.nsfw` (absent à faux), `Attachment.sensitive` (fichier que les clients masquent avant le clic). Un robot n’a pas d’âge à confirmer : il lit les salons 18+ selon ses permissions, et c’est à son auteur de réserver ses commandes pour adultes aux salons dont `nsfw` vaut vrai. `ErrorCodes.AGE_CONFIRMATION` (`40169`), `PROTECTED_ACCOUNT` (`40170`), `PROTECTION_LOCKED` (`40171`), `FAMILY_CODE_INVALID` (`40172`) et `FAMILY_REFUSED` (`40173`) concernent les clients humains.
- Audio (S5), **à lire avant de mettre à jour** : ffmpeg n’ouvre plus que des fichiers locaux, ou que `http` et `https` quand la source est une adresse web. Un robot qui joue autre chose (`rtsp`, `rtmp`, `concat`…) donne sa propre liste par l’option `protocols` de `ffmpegOpus`.
- Rappels et vocal (R2) : `ErrorCodes.REMINDER_NOTE_ON_A_SECRET` (`40164`) : une note de rappel est refusée sur un message d’une conversation secrète. `ErrorCodes.VOICE_MEMBER_AWAY` (`40165`) : déplacer en vocal un membre dont la connexion est coupée est refusé (400) ; il garde sa place et peut être déplacé à son retour, ou déconnecté tout de suite. `ErrorCodes.VOICE_ENTRY_ENDED` (`40166`) : une entrée en vocal a pris fin avant d’être confirmée, par une coupure, un départ ou une exclusion (400) ; redemandez le salon.
- Appels chiffrés (J62b) : `Channel.voice_encrypted`, `VoiceState.encrypted` et `VoiceServerUpdate.encrypted` (absents à faux). Dans un salon réglé sur « Chiffré (expérimental) », un robot garde sa place mais n’entend rien et n’est pas entendu : un robot vocal qui lit `encrypted: true` devrait le dire dans le salon texte plutôt que de jouer dans le vide. Un robot resté seul prend l’état de l’appel suivant sans nouveau `VOICE_SERVER_UPDATE` : l’`encrypted` des personnes qui entrent fait foi. `ErrorCodes.VOICE_ENCRYPTION_REQUIRED` (`40162`) et `ErrorCodes.VOICE_ENCRYPTED_FULL` (`40163`) concernent les clients humains.
- Demandes de messages (J63a) : `ErrorCodes.MESSAGE_REQUEST_LIMIT` (`40160`) : le message privé d’un robot peut arriver dans les demandes de la personne, trois messages au plus avant qu’elle réponde ou accepte. `ErrorCodes.MESSAGE_REQUEST_WAITING` (`40161`) concerne la personne qui reçoit la demande.
- Voix (J61b) : `ErrorCodes.VOICE_SEAT_ENDED` (`40159`) : réponse de `POST /voice/join` à un client qui revient de lui-même (`returning: true`) alors que sa place a pris fin ou qu’un autre appareil l’a prise. Les robots entrent par le gateway et ne reçoivent pas ce code.
- Voix (J61a) : `ErrorCodes.VOICE_RIGHTS_UNREADABLE` (`50005`) : le serveur n’a pas pu lire les droits vocaux, rien n’est refusé. Une `VoiceConnection` déjà établie redemande sa place toutes les 10 secondes (`unreadRetryMs`) sans compter ces essais ; à la première entrée, elle se termine avec ce code et l’appelant peut recommencer.
- Voix (J61a) : quand les droits du robot ne peuvent plus être lus pendant 90 secondes, sa place est suspendue et son lien audio fermé ; au retour, le serveur le rassied et lui envoie de lui-même un `VOICE_SERVER_UPDATE`, que la `VoiceConnection` accepte comme une réponse à sa propre demande.
- Identité (J56) : `Permissions.USE_SOUNDBOARD` (`1 << 23`, accordé par défaut et ajustable par salon) ; `UserCosmetics.profile_frame`, `display_name_style` (`DisplayNameStyle`, police parmi `NameFont`, couleurs `#RRGGBB` lues en entiers), `custom_decoration` (`CustomDecoration`, décoration PNG ou GIF de l’instance) et `tag` (`ActiveTag`, tag de serveur porté).
- `ErrorCodes.RECAP_ENCRYPTED` (`40069`) et son explication sont retirés (J51d-2) : le serveur ne renvoie plus ce code depuis le retrait du résumé de l’ancien compagnon.
- Menus (J51a-ui) : `SelectOption.emoji` (32 caractères au plus) ; au plus `max_values` options `default` ; `EntitySelectBuilder.setChannelTypes(...)` (menu de salons seulement) et `setDefaultValues(...)` (identifiants distincts, `max_values` au plus) ; `EntitySelectComponent.channel_types` et `default_values`.
- `ReadyPayload.application.sessions` (facultatif) : nombre de sessions gateway ouvertes par l’application au moment du `READY`, elle comprise (serveur J51a-1).

## 0.3.0 — 2 décembre 2026 (jalon J50b)

Couvre les primitives de l'API des robots v3 (J50a). Même API conceptuelle que le SDK Python 0.3.0, aux conventions de nommage près.

### Ajouts

- Menus contextuels : `ContextMenuCommandBuilder` (`.user(nom)`, `.message(nom)`, `setType`, `setDefaultMemberPermissions`), `bot.commands.userCommand(...)` et `messageCommand(...)`, menus dans un cog par `commands`, cibles résolues `interaction.targetUser`, `targetMember`, `targetMessage`, `targetId`, `commandType`, `isUserCommand`, `isMessageCommand`, `isContextMenu`. `SlashCommandBuilder.setDefaultMemberPermissions`. `validateCommands` compte 50 commandes slash et 5 menus `USER` et 5 menus `MESSAGE` par portée, unicité par type et nom.
- Interactions : `deadlineMs` (3 s pour un menu, 5 s pour une commande slash), `respondBy`, `tokenExpiresAt`, `expired`, `autoDefer({ ephemeral, marginMs })` et option `autoDefer` d'une commande ; `InteractionExpiredError` (`phase` `"response"` ou `"token"`) avant tout envoi hors délai, et pour un 404 d'une route à jeton ; horloge injectable (`clock` du robot ou d’une `Interaction`).
- Fichiers : `AttachmentBuilder` (chemin, `URL`, `Uint8Array`, `ArrayBuffer`, `Blob`, `ReadableStream`, itérable ; `name`, `description`, `spoiler`, `url` = `attachment://nom`), `files` sur `reply`, `update`, `followUp`, `editReply`, `editFollowUp`, `bot.sendMessage`, `bot.editMessage`, `api.sendMessage`, `api.editMessage`, `api.sendThreadMessage` ; `attachments` (pièces à garder) lors d'une modification ; `multipart/form-data` par `fetch`, `FormData` et `Blob` natifs ; `attachment://` accepté par `EmbedBuilder` (`setImage`, `setThumbnail`, `setAuthor`, `setFooter`) ; garde côté client : `EphemeralFilesError` pour une réponse éphémère avec fichiers.
- Messages privés : `bot.openDm(membre)`, `bot.sendDm(membre, texte)` (texte seul, conversation mémorisée), `api.openDm`, `api.sendDmMessage`.
- Surcharges de salon : `bot.setPermissions(salon, cible, { allow, deny, type?, reason? })` (type rôle ou membre déduit de la cible), `bot.removePermissions`, `bot.permissionOverwrites` (type `"role"` ou `"member"`), `api.setPermissions`, `api.deletePermissions` ; `Permissions.MANAGE_ROLES`, `CHANNEL_SCOPED_PERMISSIONS`, `OverwriteType`, `CommandType`.
- Exclusions : `bot.timeout(serveur, membre, durée, { reason })` avec une durée en secondes ou en texte (`10s`, `5m`, `2h`, `7d`, `1h30m`), refusée localement sous 10 secondes et au-delà de 28 jours ; `bot.untimeout`.
- Journal d'audit : `bot.auditLogs(serveur, { user, action, target, before, after, limit, pageSize })`, itérateur asynchrone paginé dans les deux sens, chaque entrée avec son `actor` ; filtres `user_id` et `after` de `api.auditLogs` ; option `{ reason }` sur toutes les actions de `RcordApi` et du robot, envoyée dans `X-Audit-Log-Reason` (encodée en URL, 512 caractères au plus).
- Inventaire J50a : `bot.bulkDelete(salon, messages, { reason })` (2 à 100 messages, identifiants ou objets, doublons retirés), `bot.createCategory`, `bot.createVoiceChannel` (catégorie, limite d'utilisateurs, position), `bot.editChannel`, `bot.deleteChannel(salon, { reason })`.
- Erreurs typées : une sous-classe de `RcordApiError` par famille (`BadRequestError`, `UnauthorizedError`, `ForbiddenError`, `NotFoundError`, `PayloadTooLargeError`, `RateLimitError`, `ServerError`) et par code utile (`DmNoSharedGuildError`, `DmBlockedError`, `DmClosedError`, `EphemeralFilesError`, `FilesLimitError`, `EmbedAttachmentError`, `OverwriteNotHeldError`, `OverwriteManageRolesError`, `OverwriteRoleAboveError`, `ContextMenuLimitError`, `CommandLimitError`, `InteractionAnsweredError`, `FollowUpLimitError`, `ModalInvalidError`, `BotTimedOutError`, `SlowmodeError`, `VoiceChannelFullError`, `ApplicationOfflineError`, `BotPeerRefusedError`, `ManagedRoleError`) ; `codeName`, `serverMessage` ; `ErrorCodes` liste tous les codes de `rcord-proto`, `explainErrorCode`, `errorCodeName`, `apiError`.
- Voix : une `VoiceConnection` par serveur, `bot.voiceConnections`, fermeture `"guild_left"` quand le robot quitte un serveur ou en est retiré ; `play` en pause pendant une reconnexion puis reprise (`whileReconnecting`, `interruptions`) ; `stop()` et `signal` interrompent aussi une source bloquée.
- Cache : `voiceState`, `voiceChannelOf`, `voiceMembers`, `memberChannelPermissions` ; fonctions pures `channelPermissions`, `layeredOverwrites`, `permissionNames`.
- Aides : `parseDuration`, `timeoutSeconds`, `formatDuration` (« 1 h 30 min »), `formatTimestamp(date, "R")` (horodatage dynamique `<t:…:R>`, date ou millisecondes), `idOf`.
- Noms qui diffèrent du SDK Python par convention : `AttachmentBuilder.from(…)` (`AttachmentBuilder.of(…)` en Python, où `from` est réservé), options en objet (`{ reason }`) contre arguments nommés (`reason=`), millisecondes (`deadlineMs`, `formatTimestamp`) contre secondes.

### Corrections

- `joinVoice` dans un second serveur fermait la connexion vocale du premier : une radio jouant sur deux serveurs s'interrompait.
- `VOICE_STATE_REFUSED` sans `guild_id` visait la première connexion en cours, même si plusieurs serveurs se connectaient : le refus est maintenant rattaché par serveur, puis par salon, et ignoré (avec un avertissement) s'il reste ambigu.
- `play` perdait toutes les trames pendant une reconnexion vocale ; il les garde désormais et reprend où il en était.
- `stop()` n'interrompait pas une source qui n'envoyait plus rien (flux HTTP bloqué) : la lecture attend maintenant la source et l'arrêt en même temps.

### Changements incompatibles avec la 0.2

| 0.2 | 0.3 | Migration |
| --- | --- | --- |
| Node 20.3 et plus | Node 22 et plus (`engines`) | Passer à Node 22 (fichiers par `FormData` et `Blob` natifs). |
| `TimeoutDuration`, `TIMEOUT_DURATIONS`, `isTimeoutDuration` | supprimés ; `timeoutSeconds`, `parseDuration`, `TIMEOUT_PRESETS` | `bot.timeout(g, m, 600, "raison")` reste valide ; écrire `bot.timeout(g, m, "10m", { reason: "raison" })` et `bot.untimeout(g, m)` au lieu de `timeout(g, m, null)` (toujours accepté). |
| `bot.setPermission(salon, cible, "role", allow, deny)` | `bot.setPermissions(salon, cible, { allow, deny })` | Le type se déduit de la cible (préciser `type: "role"` ou `"member"` pour un identifiant ambigu) ; `api.setOverwrite` reste disponible. |
| `RcordApiError` pour tout refus, `message` = texte du serveur | sous-classes par statut et par code, `message` explique le code, `serverMessage` garde le texte du serveur | `instanceof RcordApiError` reste vrai ; comparer `error.code` ou tester la sous-classe ; lire `serverMessage` pour le texte brut. |
| `joinVoice` dans un autre serveur fermait la connexion précédente | une connexion par serveur | Appeler `leaveVoice(ancienServeur)` si le robot doit vraiment changer de serveur. |
| `play` perdait les trames pendant une reconnexion | pause puis reprise | `play(source, { whileReconnecting: "drop" })` pour l'ancien comportement ; `PlaybackResult` gagne `interruptions`. |
| Commandes indexées par nom | indexées par type et nom | Un menu et une commande slash peuvent porter le même nom ; `commandNames` liste toujours les noms. |
| `editMessage` et `editReply` sans fichiers | `files` s'ajoutent aux pièces existantes ; `attachments` dit lesquelles garder | Pour donner une description ou un spoiler à un fichier ajouté, lister `attachments` (liste vide = tout retirer). |
| `bot.timeout`, `kick`, `ban`, `addRole`… prenaient un identifiant | prennent un identifiant, un `User` ou un membre (`UserLike`) | Rien à changer. |
| Agent HTTP `rcord-bot-ts/0.2` | `rcord-bot-ts/0.3` | Rien à changer. |

## 0.2.0 — 30 novembre 2026 (jalon J46)

`RcordApi` (64 routes), porte de débit à places réservées, builders validés comme le serveur, routeur et cogs, cache borné, présence, `VoiceConnection` (reconnexion, déplacement, refus), Ogg Opus, PCM et ffmpeg.
