# Journal des versions de rcord-bot (TypeScript)

## 0.5.0 — 31 décembre 2026 (jalons J67a et J67b)

Composants v2 : un message de robot entièrement mis en page. Même API conceptuelle que le SDK Python 0.5.0, aux conventions de nommage près. Toujours aucune dépendance d’exécution. La version change dans le dépôt ; le paquet n’est pas publié sur npm.

### Ajouts

- `ContainerBuilder`, `SectionBuilder`, `TextDisplayBuilder`, `MediaGalleryBuilder`, `FileBuilder`, `SeparatorBuilder` et `layout(...)`. Dès qu’un de ces composants est présent, le SDK pose `flags: 32768` (`MessageFlags.IS_COMPONENTS_V2`). Limites vérifiées avant l’envoi, les mêmes que le serveur : 40 composants imbriqués compris, 3 niveaux, 4 000 caractères de texte cumulés, 1 à 3 textes par section, 1 à 10 médias par galerie, description de 1 024 caractères, `custom_id` uniques dans tout le message, 64 Kio de JSON.
- Médias : `attachment://nom` d’un fichier envoyé avec le message, ou une adresse `/api/v1/…` déjà rendue par le serveur. Une adresse `https://` extérieure est refusée : joignez l’image, l’adresse IP des personnes qui lisent ne part ainsi vers aucun autre site.
- Lecture : `message.flags` et `message.app.layout` (l’arbre). `message.content` porte le texte lisible du message, celui des recherches, des notifications et des anciens clients ; `message.app.components` garde les rangées de la première version.
- Modification : le drapeau reste. Un message mis en page se modifie avec `components` seulement ; `attachments: []` retire les fichiers, et retirer un fichier encore cité est refusé.
- Webhooks : `flags` et `components` dans `executeWebhook`, avec des boutons de lien seulement.
- `ErrorCodes.LAYOUT_INVALID` (`40200`), `LAYOUT_MEDIA_REFUSED` (`40201`) et `LAYOUT_LOCKED` (`40202`).

### Plusieurs connexions (J67b)

- `AutoShardedClient` demande à l’instance combien de connexions ouvrir (`api.gatewayBot()`, `GET /gateway/bot`), les démarre à la cadence du serveur et range chaque serveur sur la sienne. `ShardedBotClient` prend `shardCount` et, pour répartir un robot entre plusieurs programmes, `shardIds`. Les deux héritent de `RcordBot` : commandes, cogs, cache et voix ne changent pas.
- Événements : `SHARD_READY`, `SHARD_RESUMED`, `SHARD_DISCONNECT` et `SHARD_ERROR`. `READY` arrive une seule fois, quand toutes les parts sont prêtes, avec tous les serveurs.
- Chaque part reprend seule après une coupure. Une part refusée (`4015`) ou reprise ailleurs (`4016`) s’arrête sans arrêter les autres ; un jeton révoqué arrête tout, et `onFatal` le dit une fois.
- État : `shards`, `latencies`, `shardCount`, `shardOf(guildId)` ; `latencyMs` devient une moyenne. `shardIndex(guildId, nombre)` donne la part d’un serveur.
- Trop peu de démarrages restants (`session_start_limit`) : erreur claire avec le délai, avant toute connexion. Instance injoignable au départ : nouvel essai, comme `RcordBot`.
- `CloseCode.SHARD_REFUSED`, `SHARD_REPLACED`, `SHARD_CONFLICT` et `ErrorCodes.WRONG_SHARD` (`40203`).

### De la 0.4 à la 0.5

Rien à changer dans un robot 0.4 : `ActionRowBuilder`, les embeds et `content` gardent leur forme et leurs limites, et `RcordBot` garde sa connexion unique.

Pour passer à plusieurs connexions : arrêtez l’ancien programme, puis remplacez `RcordBot` par `AutoShardedClient`. Un robot ne mélange pas les deux formes : tant que l’une est connectée, l’autre est refusée (`4014` ou `4017`). Un compteur gardé en mémoire ne voit que les serveurs des parts de son programme.

## 0.4.0 — 31 décembre 2026 (jalon J66b)

Applications installables par une personne et aide OAuth 2.0. Même API conceptuelle que le SDK Python 0.4.0, aux conventions de nommage près. Toujours aucune dépendance d’exécution. La version change dans le dépôt ; le paquet n’est pas publié sur npm.

### Ajouts

- Applications personnelles : `SlashCommandBuilder` et `ContextMenuCommandBuilder` gagnent `setIntegrationTypes("guild_install", "user_install")` et `setContexts("guild", "private_channel")` (`CommandSpec.integration_types` et `contexts`, valeurs dans `IntegrationTypes` et `InteractionContexts`). Refus local d’une liste vide, d’un doublon, d’une valeur inconnue, de `private_channel` sans `user_install` et de `bot_dm` sur un menu contextuel, comme le serveur.
- Interactions : `interaction.context`, `integrationType`, `isPersonal`, `inPrivateChannel`, `dmId` et `locale`. Une commande personnelle donne l’identité publique de la personne, les identifiants du salon et du serveur, la langue, les options et, pour un clic droit, la cible choisie (d’un message, son texte seulement). Elle ne donne ni historique, ni membres, ni nom de salon ou de serveur, ni rôles, ni pseudo, ni permissions (`appPermissions` vaut 0).
- OAuth 2.0 : `OAuthClient` (`authorizeUrl`, `start`, `readCallback`, `exchangeCode`, `refresh`, `revoke`, `user`, `guilds`, `member`), `OAuthError`, `pkcePair`, `randomToken`, `sameSecret`. PKCE en S256 seulement (`plain` est refusé), `state` exigé et comparé en temps constant, instance en `https://` ou locale, aucune redirection suivie. Le secret et les jetons sont retirés des messages d’erreur ; `JSON.stringify` et `util.inspect` d’un client ne les montrent pas.
- `Permissions.USE_EXTERNAL_APPS` (`1 << 24`, accordée par défaut à `@everyone`, réglable par salon). Sans elle, la réponse d’une application personnelle n’est visible que par la personne qui l’a lancée.
- `ErrorCodes.PERSONAL_ANSWER_REFUSED` (`40196`) : la réponse n’est pas partie ; la personne sait pourquoi, l’application non. `PERSONAL_INSTALL_REFUSED` (`40197`), `PERSONAL_APPS_FULL` (`40198`, 50 par compte) et `PERSONAL_CONTROLS` (`40199`) concernent les personnes. `RateLimits.PERSONAL_FOLLOWUPS_MAX` : 5 messages de suivi.
- `MessageInteraction.personal` : la réponse vient d’une application personnelle.

### Depuis la 0.3, avec le serveur (jalons J51 à J66a)

- « Se connecter avec rcord » (J66a) : `ErrorCodes.OAUTH_REDIRECT_REFUSED` (`40193`), `OAUTH_ACCOUNT_CHANGED` (`40194`) et `OAUTH_GRANTS_FULL` (`40195`), rendus par les écrans d’autorisation. Un jeton OAuth (`rcord_oat_…`) n’ouvre que `/oauth2/users/@me…` : le SDK d’un robot garde son en-tête `Bot`. Les aides OAuth du SDK viendront à part.
- Suppressions en rafale et résumés 18+ (défauts du lot 6) : `ErrorCodes.DELETIONS_PACED` (`40192`) : supprimer des salons, des rôles ou des webhooks passe 20 fois d’affilée par serveur, puis une fois toutes les 2 secondes, pour les personnes comme pour les robots. Le SDK attend la durée annoncée et recommence, sans bloquer les autres demandes du robot. Le journal d’audit `guild_update` peut porter `summaries_adult_rooms`. `GET /channels/{id}` donne aux robots `adult_until` : le dernier message écrit quand le salon était encore 18+.
- AutoMod par l’IA de l’instance (J65b) : actions du journal d’audit `automod_delete_message` (un message retiré après sa publication ; un robot reçoit le `MESSAGE_DELETE` habituel) et `automod_alert_review` (une alerte notée comme faux positif, ou reprise). Les messages d’un robot ne sont jamais lus par cette IA. Sans l’intention `MESSAGE_CONTENT`, un robot ne reçoit plus l’extrait repéré ni la raison d’une alerte AutoMod. `ErrorCodes.AI_EXTERNAL` (`40189`) à `AUTOMOD_AI_HELD` (`40191`) concernent les clients humains, et un robot ne reçoit pas `GUILD_AUTOMOD_UPDATE`.
- Statistiques du serveur (J65a) : action du journal d’audit `insights_update`, quand le comptage d’un serveur commence, s’arrête ou change de durée. Les statistiques elles-mêmes et l’événement `GUILD_INSIGHTS_UPDATE` sont réservés aux clients humains. Les messages d’un robot n’y sont jamais comptés, ni son arrivée sur un serveur.
- Styles de rôles, soutiens et pages publiques (J64b) : `Role.color_secondary` et `Role.style` (`"solid"` quand il est absent, `"gradient"` ou `"holographic"`), acceptés par `createRole` et `editRole`. `color` reste la première couleur : un robot qui ne lit qu’elle continue de fonctionner. Donner `color_secondary` seule choisit le dégradé ; `style: "solid"` ou la couleur 0 efface le reste ; le rôle @everyone reste sans style. `Channel.public_web` (absent à faux) : ce que les membres écrivent dans ce salon peut être lu sur le web sans compte ; les messages d’un robot n’y paraissent jamais. `CreateMessage.public_web` décrit le champ que l’application envoie quand elle montre cette marque à la personne qui écrit ; il est sans effet pour un robot. Actions du journal d’audit `boost_update` et `public_web_update`. `ErrorCodes.BOOST_ACCOUNT_AGE` (`40184`) à `PUBLIC_NAME_SHELTERED` (`40188`) concernent les clients humains, et un robot ne reçoit ni `GUILD_BOOSTS_UPDATE` ni `GUILD_PUBLIC_WEB_UPDATE`.
- Candidatures, adresse de serveur et guide (J64a) : cinq actions du journal d’audit, `admission_update`, `application_approve`, `application_reject`, `vanity_update` et `guide_update`, sans aucune réponse de candidat. Un robot s’installe comme avant, même quand le serveur examine les candidatures. Une adresse de serveur (`/invite/mon-serveur`) a la forme d’un code d’invitation : un robot qui reconnaît les invitations n’a rien à changer. `ErrorCodes.APPLICATION_REQUIRED` (`40174`) à `VANITY_HOARDING` (`40182`) concernent les clients humains. `ErrorCodes.SETTINGS_CHANGED` (`40183`) : les réglages du guide ou de l’accueil ont changé depuis leur lecture ; relisez-les, puis renvoyez le `updated_at` reçu.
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

### Passer de la 0.3 à la 0.4

Un robot qui ne propose rien aux personnes fonctionne sans changement. Les points à relire :

| 0.3 | 0.4 | Migration |
| --- | --- | --- |
| `InteractionPayload.guild_id` toujours présent | facultatif ; `interaction.guildId` vaut `""` dans une conversation privée | Tester `interaction.guildId === ""` avant une lecture du serveur. Une commande sans `private_channel` n’est pas concernée. |
| `interaction.targetMember` rempli pour un menu sur une personne | absent pour une commande personnelle | Lire `interaction.targetMember?.role_ids ?? []`. |
| `ContextMenuCommandBuilder.toJSON()` ne vérifiait que le nom | vérifie toute la commande et lève `BuilderError` | Corriger la commande signalée ; le serveur la refusait déjà. |
| 10 messages de suivi | 5 pour une commande personnelle, 10 sinon | Regrouper les suivis, ou modifier la réponse. |
| `@nom` et `@Rôle` deviennent des mentions | ils restent du texte pour une commande personnelle | Écrire `<@id>` ou `<@&id>`. |
| `ErrorCodes.RECAP_ENCRYPTED` | retiré | Supprimer la comparaison : le serveur ne renvoie plus ce code. |
| `ffmpegOpus` ouvrait toute adresse | fichiers locaux, ou `http` et `https` | Donner `protocols` pour une autre source. |
| Agent HTTP `rcord-bot-ts/0.3` | `rcord-bot-ts/0.4` | Rien à changer. |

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
