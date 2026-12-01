# rcord-bot (Python)

SDK officiel pour écrire un robot rcord en Python 3.11 ou plus, en `asyncio`, avec **la seule bibliothèque standard**, typé strictement (`py.typed`, zéro erreur `pyright --strict`, donc zéro erreur Pylance). Il couvre toute l'API des robots (J31, J32, J45) : REST complet, gateway robuste, client WebSocket RFC 6455 intégré, commandes slash et sous-commandes, boutons, menus, modales, réponses différées et suivis, cache local borné, routeur d'interactions et cogs à décorateurs, voix (paquets Opus de 20 ms, fichiers Ogg Opus, pont ffmpeg facultatif).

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
- `examples/community_bot.py` : robot communautaire complet façon DraftBot, en six cogs (accueil, utilitaires, modération, tickets et candidatures, menu de rôles, radio), identique au robot TypeScript.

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

## Interactions

`reply`, `reply_ephemeral`, `update`, `defer(ephemeral=…)`, `defer_update`, `show_modal`, `autocomplete`, `edit_reply`, `delete_reply`, `follow_up`, `edit_follow_up`, `delete_follow_up` et `respond(...)` qui choisit seul. Lecture typée : `get_string`, `get_integer`, `get_number`, `get_boolean`, `get_user_id`, `get_channel_id`, `get_role_id`, `require_string`, `subcommand`, `focused`, `values`, `field`, `require_field`, `fields`. Répondez ou différez dans les 5 secondes.

## API REST typée

`bot.api` (`RcordApi`) expose les 64 routes ouvertes aux robots (`BOT_ROUTES`), avec des modèles `TypedDict` (`rcord_bot.models`). Débit tenu d'avance (20 requêtes par 10 secondes, 4 places réservées aux réponses d'interaction), pause globale sur 429 selon `retry_after` ou `Retry-After`, erreurs `RcordApiError` et `RcordNetworkError`, nouvel essai des lectures sur 502, 503, 504 et coupure. Options : `rate_limit=RateLimit(...)` ou `False`, `on_rate_limit=...`, `transport=...` (tests).

Le jeton ne part qu'en `https://` et `wss://`, ou vers la boucle locale (`localhost`, `*.localhost`, `127.0.0.0/8`, `[::1]`) : une adresse `http://` ou `ws://` vers une autre machine lève `ValueError` dès la construction, sauf `allow_insecure=True` (réseau de test de confiance seulement). Le transport par défaut ne suit aucune redirection (une réponse 3xx devient `RcordApiError`), le jeton d'un webhook est remplacé par `***` dans les erreurs, et un segment de chemin vide, `.` ou `..` lève `ValueError` avant tout envoi.

## Présence

`await bot.set_presence({"status": "dnd", "activities": [{"kind": "playing", "name": "rcord"}], "activities_in_guilds": True})` envoie l'opcode 3, renvoyé de lui-même après `READY` et `RESUMED`.

## Cache

`bot.cache` (`BotCache`) : guildes, salons, rôles et membres en LRU bornées, tenues par les événements du gateway, vidées à chaque `READY`, relues en REST si absentes (`guild`, `channel`, `guild_channels`, `guild_roles`, `role`, `member`, `member_permissions`) ; `cache=False` le coupe.

## Voix

```python
connection = await bot.join_voice(guild_id, channel_id)
connection.on("disconnect", lambda info: print(info.reason))
result = await connection.play(ogg_opus_packets("musique.opus"))
await connection.disconnect()
```

Cadence de 50 paquets par seconde, refus explicite d'un paquet qui ne fait pas 20 ms, `stop()`, `set_mute`, `set_deaf`, `move`. Reconnexion après coupure, déplacement par un modérateur ou reprise du gateway (3 essais par minute), arrêt sur refus définitif ou retrait par un modérateur. Sources : `ogg_opus_packets` (fichier, octets ou flux), `silence`, `encode_ogg_opus`, `sine_wave` (PCM 48 kHz), `ffmpeg_opus(source)` (fichier quelconque ou PCM, si ffmpeg est installé).

## Contrôles

```bash
python -B -m unittest discover -s tests          # unitaires, et tests réels si target/debug/rcord-server et rcord-voice existent
npx pyright@1.1.408                               # pyrightconfig.json : mode strict, Python 3.11
```

Les tests réels (`tests/test_live.py`) démarrent un `rcord-server` éphémère (et `rcord-voice` pour le SFU) sous `target/` ; `RCORD_SERVER_BIN` et `RCORD_VOICE_BIN` choisissent les exécutables.
