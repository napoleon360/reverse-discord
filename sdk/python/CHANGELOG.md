# Journal des versions de rcord-bot (Python)

## 0.5.0 — 31 décembre 2026 (jalons J67a et J67b)

Composants v2 : un message de robot entièrement mis en page. Même API conceptuelle que le SDK TypeScript 0.5.0, aux conventions de nommage près. Toujours aucune dépendance d’exécution. La version change dans le dépôt ; le paquet n’est pas publié sur PyPI.

### Ajouts

- `ContainerBuilder`, `SectionBuilder`, `TextDisplayBuilder`, `MediaGalleryBuilder`, `FileBuilder`, `SeparatorBuilder` et `layout_of(...)`. Dès qu’un de ces composants est présent, le SDK pose `flags: 32768` (`MessageFlags.IS_COMPONENTS_V2`). Limites vérifiées avant l’envoi, les mêmes que le serveur : 40 composants imbriqués compris, 3 niveaux, 4 000 caractères de texte cumulés, 1 à 3 textes par section, 1 à 10 médias par galerie, description de 1 024 caractères, `custom_id` uniques dans tout le message, 64 Kio de JSON.
- Médias : `attachment://nom` d’un fichier envoyé avec le message, ou une adresse `/api/v1/…` déjà rendue par le serveur. Une adresse `https://` extérieure est refusée : joignez l’image, l’adresse IP des personnes qui lisent ne part ainsi vers aucun autre site.
- Lecture : `message.flags` et `message.app.layout` (l’arbre). `message.content` porte le texte lisible du message, celui des recherches, des notifications et des anciens clients ; `message.app.components` garde les rangées de la première version.
- Modification : le drapeau reste. Un message mis en page se modifie avec `components` seulement ; `attachments=[]` retire les fichiers, et retirer un fichier encore cité est refusé.
- Webhooks : `flags` et `components` dans `execute_webhook`, avec des boutons de lien seulement.
- `ErrorCodes.LAYOUT_INVALID` (`40200`), `LAYOUT_MEDIA_REFUSED` (`40201`) et `LAYOUT_LOCKED` (`40202`).

### Plusieurs connexions (J67b)

- `AutoShardedClient` demande à l’instance combien de connexions ouvrir (`api.gateway_bot()`, `GET /gateway/bot`), les démarre à la cadence du serveur et range chaque serveur sur la sienne. `ShardedBotClient` prend `shard_count` et, pour répartir un robot entre plusieurs programmes, `shard_ids`. Les deux héritent de `RcordBot` : commandes, cogs, cache et voix ne changent pas.
- Événements : `SHARD_READY`, `SHARD_RESUMED`, `SHARD_DISCONNECT` et `SHARD_ERROR`. `READY` arrive une seule fois, quand toutes les parts sont prêtes, avec tous les serveurs.
- Chaque part reprend seule après une coupure. Une part refusée (`4015`) ou reprise ailleurs (`4016`) s’arrête sans arrêter les autres ; un jeton révoqué arrête tout, et `on_fatal` le dit une fois.
- État : `shards`, `latencies`, `shard_count`, `shard_of(guild_id)` ; `latency` devient une moyenne. `shard_index(guild_id, nombre)` donne la part d’un serveur.
- Trop peu de démarrages restants (`session_start_limit`) : erreur claire avec le délai, avant toute connexion. Instance injoignable au départ : nouvel essai, comme `RcordBot`.
- `CloseCode.SHARD_REFUSED`, `SHARD_REPLACED`, `SHARD_CONFLICT` et `ErrorCodes.WRONG_SHARD` (`40203`).

### De la 0.4 à la 0.5

Rien à changer dans un robot 0.4 : `ActionRowBuilder`, les embeds et `content` gardent leur forme et leurs limites, et `RcordBot` garde sa connexion unique.

Pour passer à plusieurs connexions : arrêtez l’ancien programme, puis remplacez `RcordBot` par `AutoShardedClient`. Un robot ne mélange pas les deux formes : tant que l’une est connectée, l’autre est refusée (`4014` ou `4017`). Un compteur gardé en mémoire ne voit que les serveurs des parts de son programme.

## 0.4.0 — 31 décembre 2026 (jalon J66b)

Applications installables par une personne et aide OAuth 2.0. Même API conceptuelle que le SDK TypeScript 0.4.0, aux conventions de nommage près. Toujours la seule bibliothèque standard. La version change dans le dépôt ; le paquet n’est pas publié sur PyPI.

### Ajouts

- Applications personnelles : `SlashCommandBuilder(..., integration_types=, contexts=)` et `ContextMenuCommandBuilder(..., integration_types=, contexts=)`, `set_integration_types(["guild_install", "user_install"])` et `set_contexts(["guild", "private_channel"])`. Refus local d’une liste vide, d’un doublon, d’une valeur inconnue, de `private_channel` sans `user_install` et de `bot_dm` sur un menu contextuel, comme le serveur.
- Interactions : `interaction.integration_type`, `is_personal`, `in_private_channel` et `locale`, à côté de `context` et `dm_id`. Une commande personnelle donne l’identité publique de la personne, les identifiants du salon et du serveur, la langue, les options et, pour un clic droit, la cible choisie (d’un message, son texte seulement). Elle ne donne ni historique, ni membres, ni nom de salon ou de serveur, ni rôles, ni pseudo, ni permissions (`app_permissions` vaut 0).
- OAuth 2.0 : `OAuthClient` (`authorize_url`, `start`, `read_callback`, `exchange_code`, `refresh`, `revoke`, `user`, `guilds`, `member`), `OAuthError`, `OAuthTokens`, `pkce_pair`, `random_token`. PKCE en S256 seulement (`plain` est refusé), `state` exigé et comparé en temps constant, instance en `https://` ou locale, aucune redirection suivie. Le secret et les jetons sont retirés des messages d’erreur et de `repr` ; un client ne se sérialise pas.
- `Permissions.USE_EXTERNAL_APPS` (`1 << 24`, accordée par défaut à `@everyone`, réglable par salon). Sans elle, la réponse d’une application personnelle n’est visible que par la personne qui l’a lancée.
- `ErrorCodes.PERSONAL_ANSWER_REFUSED` (`40196`) : la réponse n’est pas partie ; la personne sait pourquoi, l’application non. `PERSONAL_INSTALL_REFUSED` (`40197`), `PERSONAL_APPS_FULL` (`40198`, 50 par compte) et `PERSONAL_CONTROLS` (`40199`) concernent les personnes. `RateLimits.PERSONAL_FOLLOWUPS_MAX` : 5 messages de suivi.
- `MessageInteraction.personal` : la réponse vient d’une application personnelle.

### Depuis la 0.3, avec le serveur (jalons J51 à J66a)

- « Se connecter avec rcord » (J66a) : `ErrorCodes.OAUTH_REDIRECT_REFUSED` (`40193`), `OAUTH_ACCOUNT_CHANGED` (`40194`) et `OAUTH_GRANTS_FULL` (`40195`), rendus par les écrans d’autorisation. Un jeton OAuth (`rcord_oat_…`) n’ouvre que `/oauth2/users/@me…` : le SDK d’un robot garde son en-tête `Bot`. Les aides OAuth du SDK viendront à part.
- Suppressions en rafale et résumés 18+ (défauts du lot 6) : `ErrorCodes.DELETIONS_PACED` (`40192`) : supprimer des salons, des rôles ou des webhooks passe 20 fois d’affilée par serveur, puis une fois toutes les 2 secondes, pour les personnes comme pour les robots. Le SDK attend la durée annoncée et recommence, sans bloquer les autres demandes du robot. Le journal d’audit `guild_update` peut porter `summaries_adult_rooms`. `GET /channels/{id}` donne aux robots `adult_until` : le dernier message écrit quand le salon était encore 18+.
- Voix (défauts du lot 5) : `VoiceConnection.play` renvoie après la reconnexion le paquet refusé à l’instant même de la coupure, au lieu de le compter dans `dropped`. Avec `while_reconnecting="drop"`, rien ne change.
- AutoMod par l’IA de l’instance (J65b) : actions du journal d’audit `automod_delete_message` (un message retiré après sa publication ; un robot reçoit le `MESSAGE_DELETE` habituel) et `automod_alert_review` (une alerte notée comme faux positif, ou reprise). Les messages d’un robot ne sont jamais lus par cette IA. `OfficialAi.place` (`"machine"`, `"network"` ou `"external"`) et `OfficialAi.ai_pause` (`"awaiting_admin"` ou `"unverified"`), pour le robot officiel seulement : en pause, `enabled` vaut `False` et ni l’adresse ni le modèle ne sont donnés. Sans l’intention `MESSAGE_CONTENT`, un robot ne reçoit plus l’extrait repéré ni la raison d’une alerte AutoMod. `ErrorCodes.AI_EXTERNAL` (`40189`) à `AUTOMOD_AI_HELD` (`40191`) concernent les clients humains, et un robot ne reçoit pas `GUILD_AUTOMOD_UPDATE`.
- Statistiques du serveur (J65a) : action du journal d’audit `insights_update`, quand le comptage d’un serveur commence, s’arrête ou change de durée. Les statistiques elles-mêmes et l’événement `GUILD_INSIGHTS_UPDATE` sont réservés aux clients humains. Les messages d’un robot n’y sont jamais comptés, ni son arrivée sur un serveur.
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

### Passer de la 0.3 à la 0.4

Un robot qui ne propose rien aux personnes fonctionne sans changement. Les points à relire :

| 0.3 | 0.4 | Migration |
| --- | --- | --- |
| `InteractionPayload["guild_id"]` toujours présent | facultatif ; `interaction.guild_id` vaut `""` dans une conversation privée | Tester `if interaction.guild_id` avant une lecture du serveur. Une commande sans `private_channel` n’est pas concernée. |
| `interaction.target_member` rempli pour un menu sur une personne | `None` pour une commande personnelle | Lire `interaction.target_member["role_ids"] if interaction.target_member else []`. |
| `InteractionContext` à deux valeurs | trois : `"private_channel"` s’ajoute | Compléter un `match` exhaustif ; `in_dm` reste réservé à `"bot_dm"`. |
| `ContextMenuCommandBuilder.to_dict()` ne vérifiait que le nom | vérifie toute la commande et lève `BuilderError` | Corriger la commande signalée ; le serveur la refusait déjà. |
| 10 messages de suivi | 5 pour une commande personnelle, 10 sinon | Regrouper les suivis, ou modifier la réponse. |
| `@nom` et `@Rôle` deviennent des mentions | ils restent du texte pour une commande personnelle | Écrire `<@id>` ou `<@&id>`. |
| `ErrorCodes.RECAP_ENCRYPTED` | retiré | Supprimer la comparaison : le serveur ne renvoie plus ce code. |
| `ffmpeg_opus` ouvrait toute adresse | fichiers locaux, ou `http` et `https` | Donner `protocols` pour une autre source. |
| Agent HTTP `rcord-bot-python/0.3` | `rcord-bot-python/0.4` | Rien à changer. |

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
