from __future__ import annotations

import logging
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from rcord_bot import ActionRow, Button, Embed, Intents, Interaction, Modal, RcordBot, TextInput, silence, snowflake_time
from rcord_bot.models import ReadyPayload

TOKEN = os.environ.get("RCORD_BOT_TOKEN", "")
BASE_URL = os.environ.get("RCORD_URL", "http://127.0.0.1:8080")

if not TOKEN:
    print("Définissez RCORD_BOT_TOKEN (Paramètres → Développeurs → votre application → Robot).", file=sys.stderr)
    sys.exit(1)

logging.basicConfig(level=logging.INFO, format="[rcord-bot] %(message)s")
bot = RcordBot(TOKEN, BASE_URL, intents=Intents.GUILDS | Intents.GUILD_MESSAGES)


def pong(interaction: Interaction, round_number: int) -> tuple[Embed, ActionRow]:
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
    return embed, buttons


@bot.on_ready
async def ready(payload: ReadyPayload) -> None:
    registered = await bot.register_commands(
        [
            {"name": "ping", "description": "Mesure la latence du robot"},
            {"name": "ticket", "description": "Ouvre un ticket par formulaire"},
            {
                "name": "radio",
                "description": "Diffuse une seconde de silence Opus dans un salon vocal",
                "options": [{"name": "salon", "description": "Salon vocal", "type": "channel", "required": True}],
            },
        ]
    )
    print(f"prêt : {payload['user']['username']}, {len(registered)} commande(s) enregistrée(s)", flush=True)


@bot.on_interaction
async def interacted(interaction: Interaction) -> None:
    if interaction.is_command and interaction.command_name == "ping":
        embed, buttons = pong(interaction, 1)
        await interaction.reply(embeds=[embed], components=[buttons])
        return
    custom_id = interaction.custom_id or ""
    if custom_id.startswith("ping:again:"):
        tail = custom_id.rsplit(":", 1)[-1]
        embed, buttons = pong(interaction, int(tail) if tail.isdigit() else 1)
        await interaction.update(embeds=[embed], components=[buttons])
        return
    if custom_id == "ping:thanks":
        await interaction.reply_ephemeral(f"Avec plaisir, {interaction.user['username']} !")
        return
    if interaction.is_command and interaction.command_name == "ticket":
        await interaction.show_modal(
            Modal(
                "ticket:form",
                "Nouveau ticket",
                TextInput("subject", "Sujet", min_length=3, max_length=60),
                TextInput("details", "Détails", paragraph=True, required=False),
            )
        )
        return
    if interaction.is_modal_submit and custom_id == "ticket:form":
        await interaction.defer()
        await interaction.edit_reply(f"Ticket « {interaction.field('subject') or ''} » enregistré.")
        await interaction.follow_up(f"Merci {interaction.user['username']}, un modérateur arrive.", ephemeral=True)
        return
    if interaction.is_command and interaction.command_name == "radio":
        channel_id = interaction.get_channel_id("salon") or ""
        await interaction.reply_ephemeral("Connexion au salon vocal…")
        connection = await bot.join_voice(interaction.guild_id, channel_id)
        await connection.play(silence(50))
        await connection.disconnect()


if __name__ == "__main__":
    bot.run()
