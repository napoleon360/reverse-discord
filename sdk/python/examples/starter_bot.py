import logging
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from rcord_bot import ActionRow, Button, Embed, Intents, RcordBot, snowflake_time

TOKEN = os.environ.get("RCORD_BOT_TOKEN", "")
BASE_URL = os.environ.get("RCORD_URL", "http://127.0.0.1:8080")

if not TOKEN:
    print("Définissez RCORD_BOT_TOKEN (Paramètres → Développeurs → votre application → Robot).", file=sys.stderr)
    sys.exit(1)

logging.basicConfig(level=logging.INFO, format="[rcord-bot] %(message)s")
bot = RcordBot(TOKEN, BASE_URL, intents=Intents.GUILDS | Intents.GUILD_MESSAGES)


def pong(interaction, round_number: int) -> dict:
    latency = max(0, int(time.time() * 1000) - snowflake_time(interaction.id))
    embed = (
        Embed(title="Pong !", description=f"Latence de l'aller-retour : {latency} ms", color=0x5865F2)
        .add_field("Demandé par", interaction.user_name, inline=True)
        .add_field("Essai", str(round_number), inline=True)
        .set_footer("rcord-bot · starter Python")
    )
    buttons = ActionRow(
        Button.primary(f"ping:again:{round_number + 1}", "Relancer"),
        Button.secondary("ping:thanks", "Merci"),
    )
    return {"embeds": [embed], "components": [buttons]}


@bot.on_ready
async def ready(payload: dict) -> None:
    registered = await bot.register_commands([{"name": "ping", "description": "Mesure la latence du robot"}])
    print(f"prêt : {payload['user']['username']}, {len(registered)} commande(s) enregistrée(s)", flush=True)


@bot.on_interaction
async def interacted(interaction) -> None:
    if interaction.is_command and interaction.command_name == "ping":
        await interaction.reply(**pong(interaction, 1))
        return
    custom_id = interaction.custom_id or ""
    if custom_id.startswith("ping:again:"):
        tail = custom_id.rsplit(":", 1)[-1]
        await interaction.update(**pong(interaction, int(tail) if tail.isdigit() else 1))
        return
    if custom_id == "ping:thanks":
        await interaction.reply_ephemeral(f"Avec plaisir, {interaction.user['username']} !")


if __name__ == "__main__":
    bot.run()
