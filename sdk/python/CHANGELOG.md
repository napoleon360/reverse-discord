# Journal des versions de rcord-bot (Python)

## Non publié (jalons J51a-1, J51a-ui, J51d-1, J51d-2, J56, J61a, J61b, J63a, J62b, R2, S5, J63b, J64a et J64b)

- Styles de rôles, soutiens et pages publiques (J64b) : `Role.color_secondary` et `Role.style` (`"solid"` quand il est absent, `"gradient"` ou `"holographic"`), acceptés par `create_role` et `edit_role` (`color_secondary=`, `style=`). `color` reste la première couleur : un robot qui ne lit qu’elle continue de fonctionner. Donner `color_secondary` seule choisit le dégradé ; `style: "solid"` ou la couleur 0 efface le reste ; le rôle @everyone reste sans style. `Channel.public_web` (absent à faux) : ce que les membres écrivent dans ce salon peut être lu sur le web sans compte ; les messages d’un robot n’y paraissent jamais. `CreateMessage.public_web` décrit le champ que l’application envoie quand elle montre cette marque à la personne qui écrit ; il est sans effet pour un robot. Actions du journal d’audit `boost_update` et `public_web_update`. `ErrorCodes.BOOST_ACCOUNT_AGE` (`40184`) à `PUBLIC_NAME_SHELTERED` (`40188`) concernent les clients humains, et un robot ne reçoit ni `GUILD_BOOSTS_UPDATE` ni `GUILD_PUBLIC_WEB_UPDATE`.
- Candidatures, adresse de serveur et guide (J64a) : cinq actions du journal d’audit, `admission_update`, `application_approve`, `application_reject`, `vanity_update` et `guide_update`, sans aucune réponse de candidat. Un robot s’installe comme avant, même quand le serveur examine les candidatures. Une adresse de serveur (`/invite/mon-serveur`) a la forme d’un code d’invitation : un robot qui reconnaît les invitations n’a rien à changer. `ErrorCodes.APPLICATION_REQUIRED` (`40174`) à `VANITY_HOARDING` (`40182`) concernent les clients humains. `ErrorCodes.SETTINGS_CHANGED` (`40183`) : les réglages du guide ou de l’accueil ont changé depuis leur lecture ; relisez-les, puis renvoyez le `updated_at` reçu.
- Salons 18+ et médias sensibles (J63b) : `Channel.nsfw` et `update_channel(..., nsfw=)` (absent à faux), `Attachment.sensitive` (fichier que les clients masquent avant le clic). Un robot n’a pas d’âge à confirmer : il lit les salons 18+ selon ses permissions, et c’est à son auteur de réserver ses commandes pour adultes aux salons dont `nsfw` vaut vrai. `ErrorCodes.AGE_CONFIRMATION` (`40169`), `PROTECTED_ACCOUNT` (`40170`), `PROTECTION_LOCKED` (`40171`), `FAMILY_CODE_INVALID` (`40172`) et `FAMILY_REFUSED` (`40173`) concernent les clients humains.
- Audio (S5), **à lire avant de mettre à jour** : ffmpeg n’ouvre plus que des fichiers locaux, ou que `http` et `https` quand la source est une adresse web. Un robot qui joue autre chose (`rtsp`, `rtmp`, `concat`…) donne sa propre liste par l’argument `protocols` de `ffmpeg_opus`.
- Rappels et vocal (R2) : `ErrorCodes.REMINDER_NOTE_ON_A_SECRET` (`40164`) : une note de rappel est refusée sur un message d’une conversation secrète. `ErrorCodes.VOICE_MEMBER_AWAY` (`40165`) : déplacer en vocal un membre dont la connexion est coupée est refusé (400) ; il garde sa place et peut être déplacé à son retour, ou déconnecté tout de suite. `ErrorCodes.VOICE_ENTRY_ENDED` (`40166`) : une entrée en vocal a pris fin avant d’être confirmée, par une coupure, un départ ou une exclusion (400) ; redemandez le salon.
- Appels chiffrés (J62b) : `Channel.voice_encrypted`, `VoiceState.encrypted` et `VoiceServerUpdate.encrypted` (absents à faux). Dans un salon réglé sur « Chiffré (expérimental) », un robot garde sa place mais n’entend rien et n’est pas entendu : un robot vocal qui lit `encrypted: true` devrait le dire dans le salon texte plutôt que de jouer dans le vide. Un robot resté seul prend l’état de l’appel suivant sans nouveau `VOICE_SERVER_UPDATE` : l’`encrypted` des personnes qui entrent fait foi. `ErrorCodes.VOICE_ENCRYPTION_REQUIRED` (`40162`) et `ErrorCodes.VOICE_ENCRYPTED_FULL` (`40163`) concernent les clients humains.
- Demandes de messages (J63a) : `ErrorCodes.MESSAGE_REQUEST_LIMIT` (`40160`) : le message privé d’un robot peut arriver dans les demandes de la personne, trois messages au plus avant qu’elle réponde ou accepte. `ErrorCodes.MESSAGE_REQUEST_WAITING` (`40161`) concerne la personne qui reçoit la demande.
- Voix (J61b) : `ErrorCodes.VOICE_SEAT_ENDED` (`40159`) : réponse de `POST /voice/join` à un client qui revient de lui-même (`returning: true`) alors que sa place a pris fin ou qu’un autre appareil l’a prise. Les robots entrent par le gateway et ne reçoivent pas ce code.
- Voix (J61a) : `ErrorCodes.VOICE_RIGHTS_UNREADABLE` (`50005`) : le serveur n’a pas pu lire les droits vocaux, rien n’est refusé. Une `VoiceConnection` déjà établie redemande sa place toutes les 10 secondes (`unread_retry`) sans compter ces essais ; à la première entrée, elle se termine avec ce code et l’appelant peut recommencer.
- Voix (J61a) : quand les droits du robot ne peuvent plus être lus pendant 90 secondes, sa place est suspendue et son lien audio fermé ; au retour, le serveur le rassied et lui envoie de lui-même un `VOICE_SERVER_UPDATE`, que la `VoiceConnection` accepte comme une réponse à sa propre demande.
- Identité (J56) : `Permissions.USE_SOUNDBOARD` (`1 << 23`, accordé par défaut et ajustable par salon) ; `UserCosmetics.profile_frame`, `display_name_style` (`DisplayNameStyle`, police parmi `NameFont`), `custom_decoration` (`CustomDecoration`) et `tag` (`ActiveTag`, tag de serveur porté).
- `ErrorCodes.RECAP_ENCRYPTED` (`40069`) et son explication sont retirés (J51d-2) : le serveur ne renvoie plus ce code depuis le retrait du résumé de l’ancien compagnon.
- Bot officiel (J51d-1) : contexte des commandes, `InteractionContext` (`"guild"` ou `"bot_dm"`), `SlashCommandBuilder(..., contexts=[...])` et `set_contexts(...)`, refus local d’une liste vide, d’un doublon, d’un contexte inconnu ou de `bot_dm` sur un menu contextuel. Seul le bot officiel de l’instance peut déclarer `bot_dm` (le serveur répond `40048` aux autres).
- Interactions en message privé (J51d-1) : `Interaction.context`, `Interaction.in_dm`, `Interaction.dm_id` ; `guild_id` vaut `""` dans un MP. `InteractionPayload.guild_id` devient facultatif.
- `bot.send_dm(membre, texte="", *, embeds=, components=, files=)` : fiches, boutons et fichiers, que le serveur n’accepte que du bot officiel ; un autre robot reste au texte seul. Refus local d’un MP vide.
- `User.official` (facultatif), `DmMessage.app` (fiche et composants d’un message de robot), `CommandSpec.contexts`, `OfficialAi` et `api.official_ai()` (`GET /official-bot/ai`, réglage d’IA de l’instance, jamais de clé).

- Menus (J51a-ui) : `SelectMenuBuilder.add_option(..., emoji=)` (32 caractères au plus) ; au plus `max_values` options `default` ; `EntitySelectBuilder(..., channel_types=, default_values=)`, `set_channel_types(...)` (menu de salons seulement), `set_default_values(...)` (identifiants distincts, `max_values` au plus), aussi en arguments de `users`, `roles` et `channels`.
- `ApplicationInfo.sessions` (facultatif) : nombre de sessions gateway ouvertes par l’application au moment du `READY`, elle comprise (serveur J51a-1). Un robot qui ne doit tourner qu’une fois s’arrête quand il vaut plus de 1.
- `GatewayFatalError.close_code` porte désormais le code de fermeture qui a rendu l’erreur fatale (par exemple `4014`, sessions trop nombreuses) ; il valait toujours `None`.

## 0.3.0 — 2 décembre 2026 (jalon J50b)

Couvre les primitives de l'API des robots v3 (J50a). Même API conceptuelle que le SDK TypeScript 0.3.0, aux conventions de nommage près (`snake_case`, arguments nommés). Toujours la seule bibliothèque standard, Python 3.11 et plus, zéro erreur `pyright --strict`.

### Ajouts

- Menus contextuels : `ContextMenuCommandBuilder` (`.user(nom)`, `.message(nom)`, `default_member_permissions=`), décorateurs `@user_command(...)` et `@message_command(...)` dans un cog, `@bot.user_command(...)` et `@bot.message_command(...)`, `router.user_command(...)` et `router.message_command(...)` ; cibles résolues `interaction.target_user`, `target_member`, `target_message`, `target_id`, `command_type`, `is_user_command`, `is_message_command`, `is_context_menu`. `SlashCommandBuilder(..., default_member_permissions=)`. `validate_commands` compte 50 commandes slash et 5 menus de chaque type par portée.
- Interactions : `deadline` (3 s pour un menu, 5 s pour une commande slash), `respond_by`, `token_expires_at`, `expired`, `auto_defer(ephemeral=, margin=)` et `auto_defer=True` ou `AutoDefer(ephemeral=True)` sur une commande ; `InteractionExpiredError` (`phase` `"response"` ou `"token"`) ; horloge injectable (`clock=` du robot ou d'une `Interaction`).
- Fichiers : `AttachmentBuilder(chemin | octets | fichier binaire | itérable asynchrone, name=, description=, spoiler=)`, `files=[...]` sur `reply`, `update`, `follow_up`, `edit_reply`, `edit_follow_up`, `bot.send_message`, `bot.edit_message` ; `attachments=[...]` (pièces à garder) ; multipart écrit à la main (`multipart_body`), envoyé par `urllib` ; `attachment://` accepté par `EmbedBuilder` ; `EphemeralFilesError` avant l'envoi d'une réponse éphémère avec fichiers.
- Messages privés : `bot.open_dm(membre)`, `bot.send_dm(membre, texte)` (texte seul), `api.open_dm`, `api.send_dm_message`.
- Surcharges de salon : `bot.set_permissions(salon, cible, allow=, deny=, type=, reason=)`, `bot.remove_permissions`, `bot.permission_overwrites`, `api.set_permissions`, `api.delete_permissions` ; `Permissions.MANAGE_ROLES`, `CHANNEL_SCOPED_PERMISSIONS`, `OverwriteType`, `CommandType`.
- Exclusions : `bot.timeout(serveur, membre, "10m", reason=)` (secondes ou texte `10s`, `5m`, `2h`, `7d`, refus local sous 10 s et au-delà de 28 jours), `bot.untimeout`.
- Journal d'audit : `bot.audit_logs(serveur, user=, action=, target=, before=, after=, limit=, page_size=)`, itérateur asynchrone paginé, chaque entrée avec `actor` ; `reason=` sur toutes les actions de `RcordApi` et du robot, envoyée dans `X-Audit-Log-Reason`.
- Inventaire J50a : `bot.bulk_delete(salon, messages, reason=)` (2 à 100), `bot.create_category`, `bot.create_voice_channel`, `bot.edit_channel`, `bot.delete_channel(salon, reason=)`.
- Erreurs typées : mêmes sous-classes qu'en TypeScript (`ForbiddenError`, `NotFoundError`, `DmBlockedError`, `EphemeralFilesError`, `OverwriteRoleAboveError`…), `code_name`, `server_message`, `ErrorCodes` complet, `explain_error_code`, `error_code_name`, `api_error`.
- Voix : une `VoiceConnection` par serveur, `bot.voice_connections`, fermeture `"guild_left"` ; `play` en pause pendant une reconnexion (`while_reconnecting`, `interruptions`) ; `stop()` et `stop=` (un `asyncio.Event`) interrompent une source bloquée.
- Cache : `voice_state`, `voice_channel_of`, `voice_members`, `member_channel_permissions` ; `channel_permissions`, `layered_overwrites`, `permission_names`, `MemberAccess`.
- Aides : `parse_duration`, `timeout_seconds`, `format_duration`, `format_timestamp(instant, "R")` (`datetime` ou secondes Unix), `id_of`.
- Noms qui diffèrent du SDK TypeScript par convention : `AttachmentBuilder.of(…)` (`from` est un mot réservé de Python ; `AttachmentBuilder.from` en TypeScript), arguments nommés (`reason=`) contre options en objet, secondes (`deadline`, `format_timestamp`) contre millisecondes.

### Corrections

- `join_voice` dans un second serveur fermait la connexion vocale du premier.
- `VOICE_STATE_REFUSED` sans `guild_id` visait la première connexion en cours ; il est rattaché par serveur, puis par salon, et ignoré s'il reste ambigu.
- `play` perdait les trames pendant une reconnexion ; `stop()` n'interrompait pas une source bloquée.
- Le routeur envoyait toute interaction d'un type inconnu vers les menus déroulants (`select`) ; il l'ignore désormais.

### Changements incompatibles avec la 0.2

| 0.2 | 0.3 | Migration |
| --- | --- | --- |
| `TimeoutDuration`, `TIMEOUT_DURATIONS`, `timeout_duration()` | supprimés ; `timeout_seconds`, `parse_duration`, `TIMEOUT_PRESETS` | `await bot.timeout(g, m, "10m", reason="Spam")` ; `bot.untimeout(g, m)` au lieu de `timeout(g, m, None)` (toujours accepté). |
| `bot.set_permission(salon, cible, "role", allow, deny)` | `bot.set_permissions(salon, cible, allow=, deny=)` | Le type se déduit de la cible (`type="role"` ou `"member"` pour un identifiant ambigu) ; `api.set_overwrite` reste disponible. |
| `RcordApiError` pour tout refus, `message` = texte du serveur | sous-classes par statut et par code, `str(error)` explique le code, `server_message` garde le texte brut | `isinstance(error, RcordApiError)` reste vrai ; `error.message` garde le texte du serveur. |
| `join_voice` dans un autre serveur fermait la connexion précédente | une connexion par serveur | Appeler `leave_voice(ancien_serveur)` si besoin. |
| `play` perdait les trames pendant une reconnexion | pause puis reprise | `play(source, while_reconnecting="drop")` pour l'ancien comportement ; `PlaybackResult.interruptions` (valeur par défaut 0). |
| Commandes indexées par nom | indexées par type et nom | Rien à changer pour les commandes slash. |
| `edit_message` et `edit_reply` sans fichiers | `files=` s'ajoutent, `attachments=` dit quoi garder | Lister `attachments=` pour décrire un fichier ajouté. |
| Agent HTTP `rcord-bot-python/0.2` | `rcord-bot-python/0.3` | Rien à changer. |

## 0.2.0 — 30 novembre 2026 (jalon J46)

`RcordApi` (64 routes), porte de débit, builders validés comme le serveur, routeur et cogs à décorateurs, cache borné, présence, `VoiceConnection`, Ogg Opus, PCM et ffmpeg, client WebSocket intégré.
