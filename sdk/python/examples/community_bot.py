from __future__ import annotations

import asyncio
import logging
import os
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from rcord_bot import (
    ActionRowBuilder,
    ButtonBuilder,
    Cog,
    Colors,
    EmbedBuilder,
    Intents,
    Interaction,
    ModalBuilder,
    Permissions,
    RateLimitEvent,
    RcordApiError,
    RcordBot,
    SelectMenuBuilder,
    SlashCommandBuilder,
    SubcommandBuilder,
    TextInputBuilder,
    button,
    has_permission,
    listener,
    modal,
    ogg_opus_packets,
    select,
    silence,
    slash,
    slash_group,
    snowflake_time,
    timeout_duration,
)
from rcord_bot.models import Channel, ChannelKind, MemberAddPayload, Role

TOKEN = os.environ.get("RCORD_BOT_TOKEN", "")
BASE_URL = os.environ.get("RCORD_URL", "http://127.0.0.1:8080")
MELODY = Path(__file__).resolve().parent / "assets" / "melody.opus"

if not TOKEN:
    print("Définissez RCORD_BOT_TOKEN (Paramètres → Développeurs → votre application → Robot).", file=sys.stderr)
    sys.exit(1)

logging.basicConfig(level=logging.INFO, format="[communauté] %(message)s")
bot = RcordBot(
    TOKEN,
    BASE_URL,
    intents=Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.GUILD_VOICE_STATES,
    sync_commands=True,
    on_rate_limit=lambda event: rate_limited(event),
)


async def allowed(interaction: Interaction, permission: int) -> bool:
    granted = await bot.cache.member_permissions(interaction.guild_id, interaction.user["id"])
    if has_permission(granted, permission):
        return True
    await interaction.respond("Vous n'avez pas la permission nécessaire pour cette commande.", ephemeral=True)
    return False


async def channel_named(guild_id: str, name: str, kind: ChannelKind) -> Channel | None:
    channels = await bot.cache.guild_channels(guild_id)
    return next((channel for channel in channels if channel["name"] == name and channel["kind"] == kind), None)


class UtilityCog(Cog):
    name = "utility"

    def pong(self, interaction: Interaction, round_number: int) -> tuple[EmbedBuilder, ActionRowBuilder]:
        latency = max(0, int(time.time() * 1000) - snowflake_time(interaction.id))
        gateway = "?" if bot.latency is None else str(round(bot.latency * 1000))
        embed = (
            EmbedBuilder("Pong !", f"Aller-retour : {latency} ms · gateway : {gateway} ms", Colors.BLURPLE)
            .add_fields(("Demandé par", interaction.user_name, True), ("Essai", str(round_number), True))
            .set_timestamp()
        )
        return embed, ActionRowBuilder(ButtonBuilder.primary(f"ping:again:{round_number + 1}", "Relancer"))

    @slash(SlashCommandBuilder("ping", "Mesure la latence du robot"))
    async def ping(self, interaction: Interaction) -> None:
        embed, row = self.pong(interaction, 1)
        await interaction.reply(embeds=[embed], components=[row])

    @button("ping:again:")
    async def again(self, interaction: Interaction) -> None:
        tail = interaction.custom_id_parts[2] if len(interaction.custom_id_parts) > 2 else "1"
        embed, row = self.pong(interaction, int(tail) if tail.isdigit() else 1)
        await interaction.update(embeds=[embed], components=[row])

    @slash(SlashCommandBuilder("serveur", "Présente le serveur"), cooldown=5.0)
    async def server(self, interaction: Interaction) -> None:
        await interaction.defer()
        guild = await bot.cache.guild(interaction.guild_id)
        channels = await bot.cache.guild_channels(interaction.guild_id)
        roles = await bot.cache.guild_roles(interaction.guild_id)
        embed = EmbedBuilder(guild["name"], color=Colors.GREEN).add_fields(
            ("Salons", str(len(channels)), True),
            ("Rôles", str(len(roles)), True),
            ("Propriétaire", f"<@{guild['owner_id']}>", True),
        )
        await interaction.respond(embeds=[embed])


class WelcomeCog(Cog):
    name = "welcome"

    @listener("GUILD_MEMBER_ADD")
    async def welcome(self, member: MemberAddPayload) -> None:
        if member["user"].get("bot"):
            return
        channel = await channel_named(member["guild_id"], "bienvenue", "text")
        if channel is None:
            return
        embed = EmbedBuilder(
            "Bienvenue !",
            f"Bienvenue <@{member['user']['id']}> sur le serveur, présente-toi et choisis tes rôles avec /roles.",
            Colors.FUCHSIA,
        )
        await bot.send_message(channel["id"], embeds=[embed])


class ModerationCog(Cog):
    name = "moderation"

    def __init__(self) -> None:
        super().__init__()
        self.warnings: dict[str, int] = {}

    mod = slash_group(
        SlashCommandBuilder("mod", "Outils de modération")
        .add_subcommand(SubcommandBuilder("avertir", "Avertit un membre").add_user_option("membre", "Membre visé", required=True).add_string_option("raison", "Raison", required=True, max_length=200))
        .add_subcommand(
            SubcommandBuilder("exclure", "Exclut temporairement un membre")
            .add_user_option("membre", "Membre visé", required=True)
            .add_integer_option("duree", "Durée", required=True, choices=[("1 minute", 60), ("10 minutes", 600), ("1 heure", 3_600), ("1 jour", 86_400)])
        )
        .add_subcommand(SubcommandBuilder("expulser", "Expulse un membre").add_user_option("membre", "Membre visé", required=True).add_string_option("raison", "Raison"))
        .add_subcommand(SubcommandBuilder("purge", "Supprime les derniers messages du salon").add_integer_option("nombre", "De 2 à 100", required=True, min_value=2, max_value=100))
    )

    @mod.subcommand("avertir")
    async def warn(self, interaction: Interaction) -> None:
        await interaction.defer()
        if not await allowed(interaction, Permissions.MODERATE_MEMBERS):
            return
        target = interaction.get_user_id("membre") or ""
        key = f"{interaction.guild_id}:{target}"
        self.warnings[key] = self.warnings.get(key, 0) + 1
        embed = (
            EmbedBuilder("Avertissement", f"<@{target}> a reçu un avertissement.", Colors.YELLOW)
            .add_fields(("Raison", interaction.require_string("raison")), ("Total", str(self.warnings[key]), True))
            .set_footer(f"Par {interaction.user_name}")
        )
        await interaction.respond(embeds=[embed])

    @mod.subcommand("exclure")
    async def mute(self, interaction: Interaction) -> None:
        await interaction.defer()
        if not await allowed(interaction, Permissions.MODERATE_MEMBERS):
            return
        target = interaction.get_user_id("membre") or ""
        seconds = timeout_duration(interaction.get_integer("duree") or 60) or 60
        await bot.api.timeout(interaction.guild_id, target, seconds, f"Exclusion par {interaction.user_name}")
        await interaction.respond(f"<@{target}> est exclu pour {seconds // 60} min.")

    @mod.subcommand("expulser")
    async def kick(self, interaction: Interaction) -> None:
        await interaction.defer()
        if not await allowed(interaction, Permissions.KICK_MEMBERS):
            return
        target = interaction.get_user_id("membre") or ""
        try:
            await bot.api.kick(interaction.guild_id, target, interaction.get_string("raison"))
        except RcordApiError as error:
            if error.is_forbidden or error.is_not_found:
                await interaction.respond("Ce membre est hors de portée du robot (hiérarchie des rôles).")
                return
            raise
        await interaction.respond(f"<@{target}> a été expulsé.")

    @mod.subcommand("purge")
    async def purge(self, interaction: Interaction) -> None:
        await interaction.defer(ephemeral=True)
        if not await allowed(interaction, Permissions.MANAGE_MESSAGES):
            return
        history = await bot.api.messages(interaction.channel_id, limit=interaction.get_integer("nombre") or 2)
        removed: list[str] = []
        if len(history) >= 2:
            removed = (await bot.api.bulk_delete(interaction.channel_id, [message["id"] for message in history]))["ids"]
        await interaction.edit_reply(f"{len(removed)} message(s) supprimé(s).")


class TicketsCog(Cog):
    name = "tickets"

    ticket = slash_group(SlashCommandBuilder("ticket", "Tickets et candidatures").add_subcommand(SubcommandBuilder("panneau", "Publie le panneau des tickets")))

    @ticket.subcommand("panneau")
    async def panel(self, interaction: Interaction) -> None:
        await interaction.defer()
        if not await allowed(interaction, Permissions.MANAGE_CHANNELS):
            return
        embed = EmbedBuilder("Besoin d'aide ?", "Ouvrez un ticket privé avec l'équipe, ou déposez votre candidature.", Colors.BLURPLE).set_footer("Support du serveur")
        row = ActionRowBuilder(ButtonBuilder.primary("ticket:open", "Ouvrir un ticket").set_emoji("🎫"), ButtonBuilder.secondary("ticket:apply", "Postuler"))
        await interaction.respond(embeds=[embed], components=[row])

    @button("ticket:open")
    async def form(self, interaction: Interaction) -> None:
        await interaction.show_modal(
            ModalBuilder(
                "ticket:form",
                "Nouveau ticket",
                TextInputBuilder("subject", "Sujet", min_length=3, max_length=60, placeholder="Remboursement, signalement…"),
                TextInputBuilder("details", "Détails", paragraph=True, required=False, max_length=1_000),
            )
        )

    @button("ticket:apply")
    async def application(self, interaction: Interaction) -> None:
        await interaction.show_modal(
            ModalBuilder(
                "ticket:application",
                "Candidature",
                TextInputBuilder("pseudo", "Pseudo", min_length=2, max_length=32),
                TextInputBuilder("age", "Âge", min_length=1, max_length=3),
                TextInputBuilder("motivation", "Motivation", paragraph=True, min_length=20, max_length=1_000),
            )
        )

    async def category(self, guild_id: str) -> Channel:
        existing = await channel_named(guild_id, "Tickets", "category")
        return existing if existing is not None else await bot.api.create_channel(guild_id, "Tickets", "category")

    @modal("ticket:form")
    async def open_ticket(self, interaction: Interaction) -> None:
        await interaction.defer(ephemeral=True)
        category = await self.category(interaction.guild_id)
        subject = interaction.require_field("subject")
        slug = re.sub(r"[^a-z0-9]", "", interaction.user["username"].lower())[:20] or interaction.user["id"]
        channel = await bot.api.create_channel(interaction.guild_id, f"ticket-{slug}", "text", parent_id=category["id"])
        access = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
        await bot.api.set_overwrite(channel["id"], bot.user["id"] if bot.user else "", "member", allow=access)
        await bot.api.set_overwrite(channel["id"], interaction.user["id"], "member", allow=access)
        await bot.api.set_overwrite(channel["id"], interaction.guild_id, "role", deny=Permissions.VIEW_CHANNEL)
        embed = (
            EmbedBuilder(f"Ticket : {subject}", interaction.field("details") or "Aucun détail fourni.", Colors.BLURPLE)
            .set_author(interaction.user_name)
            .set_timestamp()
        )
        await bot.send_message(
            channel["id"],
            f"<@{interaction.user['id']}>, l'équipe arrive.",
            embeds=[embed],
            components=[ActionRowBuilder(ButtonBuilder.danger(f"ticket:close:{channel['id']}", "Fermer le ticket"))],
        )
        await interaction.edit_reply(f"Ticket ouvert : <#{channel['id']}>")

    @modal("ticket:application")
    async def apply(self, interaction: Interaction) -> None:
        await interaction.defer(ephemeral=True)
        staff = await channel_named(interaction.guild_id, "candidatures", "text")
        embed = (
            EmbedBuilder(f"Candidature de {interaction.require_field('pseudo')}", color=Colors.GREEN)
            .add_fields(("Âge", interaction.require_field("age"), True), ("Motivation", interaction.require_field("motivation")))
            .set_timestamp()
        )
        if staff is not None:
            await bot.send_message(staff["id"], embeds=[embed])
        await interaction.respond("Candidature envoyée, merci !", embeds=[embed])

    @button("ticket:close:")
    async def close(self, interaction: Interaction) -> None:
        parts = interaction.custom_id_parts
        channel_id = parts[2] if len(parts) > 2 else interaction.channel_id
        await interaction.reply_ephemeral("Fermeture du ticket…")
        await bot.api.delete_channel(channel_id)


class RolesCog(Cog):
    name = "roles"

    async def assignable(self, guild_id: str) -> list[Role]:
        own = bot.user["id"] if bot.user else ""
        roles = await bot.cache.guild_roles(guild_id)
        member = await bot.cache.member(guild_id, own)
        top = max([0] + [role["position"] for role in roles if role["id"] in member["role_ids"]])
        offered = [role for role in roles if role["id"] != guild_id and role["id"] not in member["role_ids"] and role["position"] < top and role["permissions"] == 0]
        return offered[:25]

    @slash(SlashCommandBuilder("roles", "Choisir ses rôles"))
    async def menu(self, interaction: Interaction) -> None:
        await interaction.defer(ephemeral=True)
        roles = await self.assignable(interaction.guild_id)
        if not roles:
            await interaction.respond("Aucun rôle n'est proposé sur ce serveur.")
            return
        picker = SelectMenuBuilder("roles:pick", placeholder="Vos rôles", min_values=0, max_values=len(roles))
        for role in roles:
            picker.add_option(role["name"], role["id"])
        await interaction.respond("Choisissez vos rôles :", components=[ActionRowBuilder(picker)])

    @select("roles:pick")
    async def pick(self, interaction: Interaction) -> None:
        await interaction.defer_update()
        offered = await self.assignable(interaction.guild_id)
        member = await bot.cache.member(interaction.guild_id, interaction.user["id"])
        chosen = set(interaction.values)
        for role in offered:
            has = role["id"] in member["role_ids"]
            if role["id"] in chosen and not has:
                await bot.api.add_role(interaction.guild_id, interaction.user["id"], role["id"])
            elif role["id"] not in chosen and has:
                await bot.api.remove_role(interaction.guild_id, interaction.user["id"], role["id"])
        mentions = ", ".join(f"<@&{role_id}>" for role_id in interaction.values) or "aucun"
        await interaction.follow_up(f"Rôles mis à jour : {mentions}.", ephemeral=True)


TRACKS = [("Mélodie (fichier Ogg Opus)", "melodie"), ("Silence (2 secondes)", "silence")]


class MusicCog(Cog):
    name = "music"

    radio = slash_group(
        SlashCommandBuilder("radio", "Radio du serveur")
        .add_subcommand(
            SubcommandBuilder("jouer", "Joue une piste dans un salon vocal")
            .add_channel_option("salon", "Salon vocal", required=True)
            .add_string_option("piste", "Piste", autocomplete=True)
        )
        .add_subcommand(SubcommandBuilder("stop", "Arrête la piste en cours"))
        .add_subcommand(SubcommandBuilder("quitter", "Quitte le salon vocal"))
    )

    @radio.autocomplete("piste")
    async def tracks(self, interaction: Interaction) -> None:
        typed = interaction.focused[1].lower() if interaction.focused else ""
        await interaction.autocomplete([{"name": name, "value": value} for name, value in TRACKS if typed in name.lower() or typed in value])

    @radio.subcommand("jouer")
    async def play(self, interaction: Interaction) -> None:
        channel_id = interaction.get_channel_id("salon") or ""
        track = interaction.get_string("piste") or "melodie"
        await interaction.reply(f"Lecture de « {track} » dans <#{channel_id}>.")
        connection = await bot.join_voice(interaction.guild_id, channel_id)
        source = silence(100) if track == "silence" or not MELODY.exists() else ogg_opus_packets(MELODY)
        result = await connection.play(source)
        await interaction.follow_up(f"Piste terminée : {result.sent} trame(s) envoyée(s), {connection.listener_count} auditeur(s).")

    @radio.subcommand("stop")
    async def stop(self, interaction: Interaction) -> None:
        connection = bot.voice_connection(interaction.guild_id)
        if connection is not None:
            connection.stop()
        await interaction.reply_ephemeral("Lecture arrêtée.")

    @radio.subcommand("quitter")
    async def leave(self, interaction: Interaction) -> None:
        left = await bot.leave_voice(interaction.guild_id)
        await interaction.reply_ephemeral("Le robot quitte le salon vocal." if left else "Le robot n'est pas en vocal.")


@bot.commands.on_error
async def report(error: BaseException, interaction: Interaction) -> None:
    age = int(time.time() * 1000) - snowflake_time(interaction.id)
    print(f"[communauté] /{interaction.command_name or interaction.custom_id} ({age} ms après l'interaction) : {error}", file=sys.stderr, flush=True)


def rate_limited(event: RateLimitEvent) -> None:
    print(f"[communauté] limite de débit sur {event.method} {event.path} : pause de {round(event.wait * 1000)} ms", file=sys.stderr, flush=True)


async def main() -> None:
    for cog in (UtilityCog(), WelcomeCog(), ModerationCog(), TicketsCog(), RolesCog(), MusicCog()):
        await bot.add_cog(cog)
    runner = asyncio.create_task(bot.start())
    ready = asyncio.create_task(bot.wait_until_ready(60.0))
    done, _ = await asyncio.wait({runner, ready}, return_when=asyncio.FIRST_COMPLETED)
    if ready in done:
        name = bot.user["username"] if bot.user else "?"
        print(f"prêt : {name}, cogs {', '.join(bot.cogs)}, commandes {', '.join(bot.commands.command_names)}", flush=True)
    else:
        ready.cancel()
    await runner


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        bot.stop()
