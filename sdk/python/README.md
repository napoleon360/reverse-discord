# rcord-bot (Python)

SDK officiel et léger pour écrire un robot rcord en Python 3.11 ou plus, en `asyncio`, avec la seule bibliothèque standard : client REST (`Authorization: Bot <jeton>`, nouvel essai sur 429 selon `retry_after`), client WebSocket RFC 6455 intégré, gateway avec battement automatique, reprise de session (`Resume`) et reconnexion exponentielle, commandes slash, embeds, boutons et menus, réponses publiques, éphémères et mises à jour de message.

## Installation

```bash
pip install chemin/vers/rcord/sdk/python
```

## Exemple

`examples/starter_bot.py` répond à `/ping` par un embed (latence, demandeur, essai) et deux boutons : « Relancer » met le message à jour, « Merci » répond en éphémère.

```bash
RCORD_URL="https://pi.local" RCORD_BOT_TOKEN="votre-jeton" python examples/starter_bot.py
```

```powershell
$env:RCORD_URL = "https://pi.local"; $env:RCORD_BOT_TOKEN = "votre-jeton"; python examples/starter_bot.py
```

```python
from rcord_bot import ActionRow, Button, Embed, Intents, RcordBot

bot = RcordBot(token, "https://pi.local", intents=Intents.GUILDS | Intents.GUILD_MESSAGES)

@bot.on_ready
async def ready(payload):
    await bot.register_commands([{"name": "ping", "description": "Mesure la latence"}])

@bot.on_interaction
async def interacted(interaction):
    if interaction.command_name == "ping":
        await interaction.reply(embeds=[Embed(title="Pong !")], components=[ActionRow(Button.primary("again", "Relancer"))])

bot.run()
```

## Modales, réponses différées et suivis

```python
from rcord_bot import Modal, TextInput

@bot.on_interaction
async def interacted(interaction) -> None:
    if interaction.command_name == "ticket":
        await interaction.show_modal(Modal("ticket:form", "Nouveau ticket", TextInput("subject", "Sujet", min_length=3, max_length=60)))
    elif interaction.is_modal_submit and interaction.custom_id == "ticket:form":
        await interaction.defer()
        await interaction.edit_reply(f"Ticket « {interaction.field('subject')} » enregistré.")
        await interaction.follow_up("Un modérateur arrive.", ephemeral=True)
    elif interaction.is_autocomplete:
        await interaction.autocomplete([{"name": "Help!", "value": "help"}])
```

- `interaction.subcommand`, `interaction.option(name)` et `interaction.focused` suivent les sous-commandes et l'autocomplétion ; `defer_update()` accuse un clic.
- `EntitySelect.users|roles|channels(custom_id)` crée un menu d'entités ; `Embed` gagne `set_author`, `set_image`, `set_timestamp` et `set_footer_icon`.
- Gestion du serveur : `member`, `add_role`, `remove_role`, `kick`, `ban`, `unban`, `timeout`, `create_channel`, `delete_channel`, `set_permission`, `react`.

## Voix

```python
session = await bot.join_voice(guild_id, voice_channel_id)
await session.play(packets)
await session.close()
await bot.leave_voice(guild_id)
```

- Paquets Opus de 20 ms déjà encodés (1 276 octets au plus, `is_bot_opus_packet`), cadencés à 50 par seconde par `play` ; `OPUS_SILENCE` est une trame de silence. Le robot doit avoir `VIEW_CHANNEL`, `CONNECT` et `SPEAK`.

## Comportement

- `bot.on_ready`, `bot.on_message`, `bot.on_interaction` et `bot.on("EVENT")` enregistrent des fonctions (synchrones ou `async`), exécutées chacune dans sa tâche ; une exception est journalisée sans couper la connexion.
- Fermetures `4009`, `4010`, `4008`, coupure réseau : reprise de session après une attente exponentielle (0,5 à 60 s, avec gigue). `4013` : attente du `retry_after` annoncé, puis `Identify`. `4014`, jeton refusé (`Invalid Session` après `Identify`) ou mise à niveau HTTP refusée en 4xx : `GatewayFatalError`, sans nouvel essai.
- rcord n'accepte `ws://` qu'en boucle locale : depuis une autre machine, utilisez `https://` (le SDK prévient s'il voit `http://` vers une adresse distante).

## Tests

```bash
python -B -m unittest discover -s tests
```

Le test d'intégration réel (robot d'exemple contre un vrai `rcord-server`) est lancé par `sdk/ts/tests/live.test.ts`.
