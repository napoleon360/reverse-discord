# rcord-bot (Python)

SDK officiel pour écrire un robot rcord en Python 3.11 ou plus, en `asyncio`, avec **la seule bibliothèque standard**, typé strictement (`py.typed`, zéro erreur `pyright --strict`, donc zéro erreur Pylance). Il couvre toute l'API des robots (J31, J32, J45, J50a) : REST complet avec erreurs typées, gateway robuste, client WebSocket RFC 6455 intégré, commandes slash et sous-commandes, menus contextuels `USER` et `MESSAGE`, boutons, menus, modales, réponses différées (automatiques si besoin) et suivis, fichiers et `attachment://` (multipart écrit à la main), messages privés, surcharges de salon, exclusions et journal d'audit paginé, cache local borné, routeur d'interactions et cogs à décorateurs, voix sur plusieurs serveurs (paquets Opus de 20 ms, fichiers Ogg Opus, pont ffmpeg facultatif). Version 0.5.0 : nouveautés et passage depuis les versions précédentes dans [CHANGELOG.md](CHANGELOG.md).

## Installation

```bash
pip install chemin/vers/rcord/sdk/python
```

## Démarrage

```python
import os

from rcord_bot import ActionRowBuilder, ButtonBuilder, EmbedBuilder, Interaction, RcordBot, SlashCommandBuilder

bot = RcordBot(os.environ["RCORD_BOT_TOKEN"], "https://pi.local", sync_commands=True)


@bot.slash(SlashCommandBuilder("ping", "Mesure la latence"))
async def ping(interaction: Interaction) -> None:
    embed = EmbedBuilder("Pong !", color=0x5865F2)
    await interaction.reply(embeds=[embed], components=[ActionRowBuilder(ButtonBuilder.primary("ping:again", "Relancer"))])


@bot.button("ping:again")
async def again(interaction: Interaction) -> None:
    await interaction.reply_ephemeral("Encore là !")


bot.run()
```

Les anciens noms (`Embed`, `Button`, `SelectMenu`, `EntitySelect`, `ActionRow`, `TextInput`, `Modal`) restent des alias des builders.

## Exemples

- `examples/starter_bot.py` : `/ping`, `/ticket` (modale, réponse différée, suivi éphémère), `/radio`.
- `examples/community_bot.py` : exemple léger de robot communautaire, en six cogs (accueil, utilitaires, modération, tickets et candidatures, menu de rôles, radio), identique au robot TypeScript.
- `bots/nex-rcord/` (à la racine du dépôt) : Nex, le robot communautaire complet et maintenu, écrit avec ce SDK (modération, sécurité, niveaux, économie, musique, tickets, communauté, jeux, commandes personnalisées). Partez de lui pour un vrai serveur, et de l’exemple pour apprendre le SDK.

```bash
RCORD_URL="https://pi.local" RCORD_BOT_TOKEN="votre-jeton" python examples/community_bot.py
```

## Cogs

```python
from rcord_bot import Cog, Interaction, SlashCommandBuilder, SubcommandBuilder, button, listener, modal, select, slash, slash_group
from rcord_bot.models import MemberAddPayload


class ModerationCog(Cog):
    name = "moderation"

    mod = slash_group(
        SlashCommandBuilder("mod", "Modération")
        .add_subcommand(SubcommandBuilder("avertir", "Avertit").add_user_option("membre", "Membre", required=True))
    )

    @mod.subcommand("avertir")
    async def warn(self, interaction: Interaction) -> None:
        await interaction.reply(f"<@{interaction.get_user_id('membre')}> est averti.")

    @slash(SlashCommandBuilder("regles", "Affiche le règlement"), cooldown=10.0)
    async def rules(self, interaction: Interaction) -> None:
        await interaction.reply_ephemeral("Soyez courtois.")

    @button("ticket:close:")
    async def close(self, interaction: Interaction) -> None:
        await self.bot.api.delete_channel(interaction.custom_id_parts[2])

    @listener("GUILD_MEMBER_ADD")
    async def joined(self, member: MemberAddPayload) -> None:
        self.bot.log.info("arrivée de %s", member["user"]["username"])


await bot.add_cog(ModerationCog())
```

Les décorateurs (`slash`, `slash_group` avec `.subcommand(chemin)` et `.autocomplete(option)`, `button`, `select`, `modal`, `listener`) rendent des objets typés que `Cog` collecte à la création de la classe, héritage compris ; `remove_cog` retire commandes, routes et écouteurs, et un `add_cog` qui échoue ne laisse rien ; `bot.add_cog` les branche sur le routeur et `self.bot` donne accès au robot. Préfixes de `custom_id` (le plus long gagne), délais par membre (`cooldown`), message d'erreur éphémère automatique (`@bot.commands.on_error`). Sans cog : `@bot.slash(...)`, `@bot.button(...)`, `@bot.select(...)`, `@bot.modal(...)`. Une interaction non routée arrive à `@bot.on_interaction`.

## Builders

`EmbedBuilder`, `ButtonBuilder`, `SelectMenuBuilder`, `EntitySelectBuilder`, `ActionRowBuilder`, `ModalBuilder`, `TextInputBuilder`, `SlashCommandBuilder`, `SubcommandBuilder`, `SubcommandGroupBuilder` valident localement les règles du serveur et lèvent `BuilderError` (une `ValueError`) avant tout envoi : longueurs d'embed et 6 000 caractères, liens `https://`, rangées et `custom_id` uniques, menus, modales de 1 à 5 champs, noms de commande, options obligatoires d'abord, choix typés, `choices` exclusif de `autocomplete`, sous-commandes, 16 384 octets d'options (`command_problem`, `validate_commands`).

Composants v2 (0.5) : `ContainerBuilder`, `SectionBuilder`, `TextDisplayBuilder`, `MediaGalleryBuilder`, `FileBuilder`, `SeparatorBuilder` mettent en page un message entier (`IS_COMPONENTS_V2`). `content` et les embeds restent alors vides ; les images et les fichiers accompagnent le message et se citent par `attachment://nom`. 40 composants, 3 niveaux et 4 000 caractères au plus. Exemple exécuté par les tests : « Composants v2 » dans la documentation du portail des développeurs.

## Interactions

`reply`, `reply_ephemeral`, `update`, `defer(ephemeral=…)`, `defer_update`, `show_modal`, `autocomplete`, `edit_reply`, `delete_reply`, `follow_up`, `edit_follow_up`, `delete_follow_up` et `respond(...)` qui choisit seul. Lecture typée : `get_string`, `get_integer`, `get_number`, `get_boolean`, `get_user_id`, `get_channel_id`, `get_role_id`, `require_string`, `subcommand`, `focused`, `values`, `field`, `require_field`, `fields`.

- Menus contextuels : décorateurs `@user_command("Profil")` et `@message_command("Signaler")` dans un cog, `@bot.user_command(...)` et `@bot.message_command(...)` sur le robot, ou `ContextMenuCommandBuilder.user(...)` / `.message(...)` avec `default_member_permissions` (aussi sur `SlashCommandBuilder`) ; `target_user`, `target_member` et `target_message` donnent la cible résolue.
- Échéances : `deadline` vaut 3 s pour un menu, 5 s pour une commande slash ; `auto_defer=True` (ou `AutoDefer(ephemeral=True)`) sur une commande, ou `interaction.auto_defer(...)`, diffère la réponse une seconde avant l'échéance ; `InteractionExpiredError` (`phase` `"response"` ou `"token"`, 15 minutes) est levée avant tout envoi, et un 404 du serveur devient la même erreur. Horloge réglable par `clock=` sur le robot.
- Fichiers : `files=[...]` sur `reply`, `update`, `follow_up`, `edit_reply`, `edit_follow_up`, `bot.send_message` et `bot.edit_message` (`AttachmentBuilder(chemin | octets | flux, name=, description=, spoiler=)` ou un chemin) ; `attachments=[...]` (identifiants à garder) lors d'une modification ; une réponse éphémère refuse les fichiers (`EphemeralFilesError` avant l'envoi).

## Applications personnelles

`integration_types=["guild_install", "user_install"]` dit qui installe la commande, `contexts=["guild", "private_channel"]` où elle sert. L'application propose aussi l'installation par une personne dans le portail des développeurs, « Installations possibles ». La personne l'installe pour elle et s'en sert partout où elle écrit, sauf dans une conversation secrète.

Le robot n'entre nulle part : il reçoit la commande, et seulement elle. `interaction.is_personal` vaut alors vrai, `in_private_channel` dit si elle vient d'une conversation privée, `guild_id` vaut `""` dans ce cas. Pas d'historique, de membres, de noms de salon ou de serveur, de rôles ni de permissions. La réponse publique suit les droits de la personne et porte « Utilisé par » et son nom ; sans « Utiliser des applications externes » dans le salon, elle n'est visible que par elle, et le reçu ne le dit pas. Cinq messages de suivi au plus. `ErrorCodes.PERSONAL_ANSWER_REFUSED` : la réponse n'est pas partie ; la personne sait pourquoi, l'application non.

## OAuth 2.0

`OAuthClient` sert à un site, côté serveur : `start(scopes)` rend `url`, `state` et `code_verifier` à garder dans la session de la personne ; `read_callback(adresse, state)` vérifie le retour et rend le code ; `await exchange_code(code, code_verifier)`, `refresh(jeton)` et `revoke(jeton)` font le reste, `user`, `guilds` et `member` lisent ce que la personne a accepté. `authorize_url(["applications.commands"])` propose d'installer l'application pour soi.

- PKCE en S256 seulement ; une application publique (sans secret) ne peut pas s'en passer.
- Le secret ne sort ni dans une erreur ni par `repr`, et le client refuse d'être sérialisé. Ne le mettez jamais dans une page.
- Un jeton de rafraîchissement sert une fois : gardez celui que `refresh` vient de rendre.
- Une page qui ouvre l'accord dans une petite fenêtre ne reçoit rien par `window.opener` : utilisez une redirection ordinaire.

## API REST typée

`bot.api` (`RcordApi`) expose les 68 routes ouvertes aux robots (`BOT_ROUTES`), avec des modèles `TypedDict` (`rcord_bot.models`) ; chaque action accepte `reason=`, envoyée dans `X-Audit-Log-Reason`. Débit tenu d'avance (20 requêtes par 10 secondes, 4 places réservées aux réponses d'interaction), pause globale sur 429 selon `retry_after` ou `Retry-After`, nouvel essai des lectures sur 502, 503, 504 et coupure. Options : `rate_limit=RateLimit(...)` ou `False`, `on_rate_limit=...`, `transport=...` (tests).

Erreurs : chaque refus devient une sous-classe de `RcordApiError` (`ForbiddenError`, `NotFoundError`, `DmBlockedError`, `DmClosedError`, `DmNoSharedGuildError`, `EphemeralFilesError`, `OverwriteRoleAboveError`, `ContextMenuLimitError`…) avec `status`, `code`, `code_name`, `server_message` et un texte qui explique le code ; `RcordNetworkError` pour une coupure.

Raccourcis du robot : `send_message`, `edit_message`, `open_dm` et `send_dm` (texte seul), `set_permissions(salon, cible, allow=, deny=, type=, reason=)`, `remove_permissions`, `permission_overwrites`, `timeout(serveur, membre, "10m", reason=)` (10 s à 28 jours), `untimeout`, `audit_logs(serveur, user=, action=, target=, before=, after=, limit=, page_size=)` (itérateur asynchrone), `bulk_delete` (2 à 100), `create_category`, `create_voice_channel`, `edit_channel`, `delete_channel`. Aides : `parse_duration`, `format_duration`, `format_timestamp`, `permission_names`.

Le jeton ne part qu'en `https://` et `wss://`, ou vers la boucle locale (`localhost`, `*.localhost`, `127.0.0.0/8`, `[::1]`) : une adresse `http://` ou `ws://` vers une autre machine lève `ValueError` dès la construction, sauf `allow_insecure=True` (réseau de test de confiance seulement). Le transport par défaut ne suit aucune redirection (une réponse 3xx devient `RcordApiError`), le jeton d'un webhook est remplacé par `***` dans les erreurs, et un segment de chemin vide, `.` ou `..` lève `ValueError` avant tout envoi.

## Présence

`await bot.set_presence({"status": "dnd", "activities": [{"kind": "playing", "name": "rcord"}], "activities_in_guilds": True})` envoie l'opcode 3, renvoyé de lui-même après `READY` et `RESUMED`.

## Plusieurs connexions (0.5)

`AutoShardedClient(token, base_url)` remplace `RcordBot` pour un robot présent sur beaucoup de serveurs : il demande à l'instance le nombre de parts, les démarre à sa cadence et range chaque serveur sur la sienne. `ShardedBotClient(token, base_url, shard_count=4, shard_ids=[0, 1])` n'ouvre que les parts demandées, pour répartir un robot entre plusieurs programmes. `SHARD_READY`, `SHARD_RESUMED`, `SHARD_DISCONNECT` et `SHARD_ERROR` suivent chaque part ; `READY` arrive une fois, quand toutes sont prêtes. `bot.shards`, `bot.latencies` et `bot.shard_of(guild_id)` donnent l'état. Une part en échec n'arrête pas les autres ; un jeton révoqué arrête tout et le dit une fois (`on_fatal`).

## Cache

`bot.cache` (`BotCache`) : guildes, salons, rôles et membres en LRU bornées, tenues par les événements du gateway, vidées à chaque `READY`, relues en REST si absentes (`guild`, `channel`, `guild_channels`, `guild_roles`, `role`, `member`, `member_permissions`, `member_channel_permissions`) ; `voice_state`, `voice_channel_of` et `voice_members` suivent les salons vocaux ; `cache=False` le coupe.

## Voix

```python
connection = await bot.join_voice(guild_id, channel_id)
connection.on("disconnect", lambda info: print(info.reason))
result = await connection.play(ogg_opus_packets("musique.opus"))
await connection.disconnect()
```

Une connexion par serveur (`bot.voice_connection(guild_id)`, `bot.voice_connections`), fermée seule (`guild_left`) quand le robot quitte le serveur. Cadence de 50 paquets par seconde, refus explicite d'un paquet qui ne fait pas 20 ms, pause pendant une reconnexion puis reprise (`while_reconnecting="drop"` pour l'ancien comportement), `stop()` ou `stop=` (un `asyncio.Event`) qui interrompent même une source bloquée, `set_mute`, `set_deaf`, `move`. Reconnexion après coupure, déplacement par un modérateur ou reprise du gateway (3 essais par minute), arrêt sur refus définitif ou retrait par un modérateur. Sources : `ogg_opus_packets` (fichier, octets ou flux), `silence`, `encode_ogg_opus`, `sine_wave` (PCM 48 kHz), `ffmpeg_opus(source)` (fichier quelconque ou PCM, si ffmpeg est installé). ffmpeg n'ouvre alors que des fichiers locaux, ou que `http` et `https` quand la source est une adresse web ; l'argument `protocols` choisit une autre liste. Une adresse donnée par un membre peut encore viser votre propre réseau : vérifiez son hôte avant de la jouer.

## Contrôles

```bash
python -B -m unittest discover -s tests          # unitaires, et tests réels si target/debug/rcord-server et rcord-voice existent
npx pyright@1.1.408                               # pyrightconfig.json : mode strict, Python 3.11
```

Les tests réels (`tests/test_live.py`, `tests/test_j50b_live.py`, `tests/test_j66b_live.py`) démarrent un `rcord-server` éphémère (et `rcord-voice` pour le SFU) sous `target/` ; `RCORD_SERVER_BIN` et `RCORD_VOICE_BIN` choisissent les exécutables.
