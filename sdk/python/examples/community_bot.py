from __future__ import annotations

import asyncio
import logging
import os
import re
import ssl
import sys
import time
import urllib.parse
from collections.abc import AsyncIterator, Callable, Iterator
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from rcord_bot import (
    ActionRowBuilder,
    AutoDefer,
    BuilderError,
    ButtonBuilder,
    Cog,
    Colors,
    EmbedBuilder,
    ForbiddenError,
    Intents,
    Interaction,
    InteractionExpiredError,
    ModalBuilder,
    NotFoundError,
    Permissions,
    RateLimitEvent,
    RcordBot,
    SelectMenuBuilder,
    SlashCommandBuilder,
    SubcommandBuilder,
    TextInputBuilder,
    VoiceConnection,
    VoiceError,
    button,
    format_duration,
    has_permission,
    listener,
    modal,
    ogg_opus_packets,
    select,
    silence,
    slash,
    slash_group,
    snowflake_time,
    timeout_seconds,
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


NO_PERMISSION = "Vous n'avez pas la permission nécessaire pour cette commande."


async def allowed(interaction: Interaction, permission: int, scope: str = "guild") -> bool:
    if scope == "channel":
        granted = await bot.cache.member_channel_permissions(interaction.channel_id, interaction.user["id"])
    else:
        granted = await bot.cache.member_permissions(interaction.guild_id, interaction.user["id"])
    if has_permission(granted, permission):
        return True
    await interaction.reply_ephemeral(NO_PERMISSION)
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


async def top_position(guild_id: str, user_id: str) -> int:
    roles = await bot.cache.guild_roles(guild_id)
    member = await bot.cache.member(guild_id, user_id)
    return max([0] + [role["position"] for role in roles if role["id"] in member["role_ids"]])


async def target_problem(interaction: Interaction, target_id: str) -> str | None:
    guild = await bot.cache.guild(interaction.guild_id)
    own = bot.user["id"] if bot.user else ""
    if target_id == interaction.user["id"]:
        return "Vous ne pouvez pas vous modérer vous-même."
    if target_id == own:
        return "Le robot ne peut pas se modérer lui-même."
    if target_id == guild["owner_id"]:
        return "Le propriétaire du serveur ne peut pas être modéré."
    try:
        await bot.cache.member(interaction.guild_id, target_id)
    except NotFoundError:
        return f"<@{target_id}> n'est pas membre de ce serveur."
    target = await top_position(interaction.guild_id, target_id)
    if interaction.user["id"] != guild["owner_id"] and target >= await top_position(interaction.guild_id, interaction.user["id"]):
        return f"Vous ne pouvez pas modérer <@{target_id}> : son rôle le plus haut est égal ou supérieur au vôtre."
    if has_permission(await bot.cache.member_permissions(interaction.guild_id, target_id), Permissions.ADMINISTRATOR):
        return f"<@{target_id}> est administrateur du serveur : il ne peut pas être modéré."
    if target >= await top_position(interaction.guild_id, own):
        return f"<@{target_id}> est hors de portée du robot : son rôle est au-dessus de celui du robot."
    return None


def audit_reason(interaction: Interaction, fallback: str) -> str:
    given = (interaction.get_string("raison") or "").strip()
    return f"{given or fallback} (par {interaction.user_name})"


async def refused_action(interaction: Interaction, target_id: str, error: Exception) -> bool:
    if isinstance(error, ForbiddenError):
        await interaction.reply_ephemeral(f"<@{target_id}> est hors de portée du robot : son rôle est au-dessus de celui du robot.")
        return True
    if isinstance(error, NotFoundError):
        await interaction.reply_ephemeral(f"<@{target_id}> n'est pas membre de ce serveur.")
        return True
    return False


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
            .add_string_option("duree", "10s, 5m, 2h ou 7d (28 jours au plus)", required=True, max_length=20)
            .add_string_option("raison", "Raison", max_length=200)
        )
        .add_subcommand(SubcommandBuilder("expulser", "Expulse un membre").add_user_option("membre", "Membre visé", required=True).add_string_option("raison", "Raison", max_length=200))
        .add_subcommand(
            SubcommandBuilder("purge", "Supprime les derniers messages du salon")
            .add_integer_option("nombre", "De 2 à 100", required=True, min_value=2, max_value=100)
            .add_string_option("raison", "Raison", max_length=200)
        ),
        auto_defer=AutoDefer(ephemeral=True),
    )

    @mod.subcommand("avertir")
    async def warn(self, interaction: Interaction) -> None:
        target = interaction.get_user_id("membre") or ""
        if not await allowed(interaction, Permissions.MODERATE_MEMBERS):
            return
        problem = await target_problem(interaction, target)
        if problem is not None:
            await interaction.reply_ephemeral(problem)
            return
        key = f"{interaction.guild_id}:{target}"
        self.warnings[key] = self.warnings.get(key, 0) + 1
        embed = (
            EmbedBuilder("Avertissement", f"<@{target}> a reçu un avertissement.", Colors.YELLOW)
            .add_fields(("Raison", interaction.require_string("raison")), ("Total", str(self.warnings[key]), True))
            .set_footer(f"Par {interaction.user_name}")
        )
        await interaction.reply(embeds=[embed])

    @mod.subcommand("exclure")
    async def mute(self, interaction: Interaction) -> None:
        target = interaction.get_user_id("membre") or ""
        typed = interaction.get_string("duree") or ""
        if not await allowed(interaction, Permissions.MODERATE_MEMBERS):
            return
        try:
            seconds = timeout_seconds(typed)
        except BuilderError:
            await interaction.reply_ephemeral(f"Durée invalide : « {typed} ». Utilisez par exemple 10s, 5m, 2h ou 7d, entre 10 secondes et 28 jours.")
            return
        problem = await target_problem(interaction, target)
        if problem is not None:
            await interaction.reply_ephemeral(problem)
            return
        try:
            await bot.timeout(interaction.guild_id, target, seconds, audit_reason(interaction, "Exclusion"))
        except (ForbiddenError, NotFoundError) as error:
            await refused_action(interaction, target, error)
            return
        await interaction.reply(f"<@{target}> est exclu pour {format_duration(seconds)}.")

    @mod.subcommand("expulser")
    async def kick(self, interaction: Interaction) -> None:
        target = interaction.get_user_id("membre") or ""
        if not await allowed(interaction, Permissions.KICK_MEMBERS):
            return
        problem = await target_problem(interaction, target)
        if problem is not None:
            await interaction.reply_ephemeral(problem)
            return
        try:
            await bot.kick(interaction.guild_id, target, audit_reason(interaction, "Expulsion"))
        except (ForbiddenError, NotFoundError) as error:
            await refused_action(interaction, target, error)
            return
        await interaction.reply(f"<@{target}> a été expulsé.")

    @mod.subcommand("purge")
    async def purge(self, interaction: Interaction) -> None:
        if not await allowed(interaction, Permissions.MANAGE_MESSAGES, "channel"):
            return
        history = await bot.api.messages(interaction.channel_id, limit=interaction.get_integer("nombre") or 2)
        if len(history) < 2:
            await interaction.reply_ephemeral("Il faut au moins deux messages à supprimer.")
            return
        removed = await bot.bulk_delete(interaction.channel_id, history, reason=audit_reason(interaction, "Purge"))
        await interaction.reply_ephemeral(f"{len(removed['ids'])} message(s) supprimé(s).")


class TicketsCog(Cog):
    name = "tickets"

    ticket = slash_group(SlashCommandBuilder("ticket", "Tickets et candidatures").add_subcommand(SubcommandBuilder("panneau", "Publie le panneau des tickets")))

    @ticket.subcommand("panneau")
    async def panel(self, interaction: Interaction) -> None:
        if not await allowed(interaction, Permissions.MANAGE_CHANNELS):
            return
        await interaction.defer()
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


Opener = Callable[[asyncio.Event, int], AsyncIterator[bytes] | Iterator[bytes]]


async def skipping(packets: AsyncIterator[bytes], count: int) -> AsyncIterator[bytes]:
    index = 0
    async for packet in packets:
        index += 1
        if index > count:
            yield packet


class StreamCut(ConnectionError):
    pass


async def http_body(url: str) -> tuple[AsyncIterator[bytes], bool]:
    target = urllib.parse.urlsplit(url)
    secure = target.scheme == "https"
    host = target.hostname or ""
    port = target.port or (443 if secure else 80)
    reader, writer = await asyncio.wait_for(asyncio.open_connection(host, port, ssl=ssl.create_default_context() if secure else None), 10.0)
    path = (target.path or "/") + (f"?{target.query}" if target.query else "")
    writer.write(f"GET {path} HTTP/1.1\r\nHost: {target.netloc}\r\nUser-Agent: rcord-radio\r\nAccept: audio/ogg\r\nConnection: close\r\n\r\n".encode())
    await writer.drain()
    head = (await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), 10.0)).decode("latin-1").split("\r\n")
    status = head[0].split(" ")
    headers = {name.strip().lower(): value.strip() for name, _, value in (line.partition(":") for line in head[1:] if line)}
    if len(status) < 2 or status[1] != "200":
        writer.close()
        raise StreamCut(f"HTTP {status[1] if len(status) > 1 else '?'}")
    length = int(headers["content-length"]) if headers.get("content-length", "").isdigit() else None
    chunked = headers.get("transfer-encoding", "").lower() == "chunked"

    async def body() -> AsyncIterator[bytes]:
        left = length
        try:
            while left is None or left > 0:
                if chunked:
                    size = int((await asyncio.wait_for(reader.readline(), 30.0)).split(b";")[0].strip() or b"0", 16)
                    if size == 0:
                        return
                    chunk = await asyncio.wait_for(reader.readexactly(size + 2), 30.0)
                    yield chunk[:-2]
                    continue
                chunk = await asyncio.wait_for(reader.read(16_384 if left is None else min(16_384, left)), 30.0)
                if not chunk:
                    if left:
                        raise StreamCut(f"the stream stopped {left} bytes before its end")
                    return
                if left is not None:
                    left -= len(chunk)
                yield chunk
        except asyncio.IncompleteReadError as error:
            raise StreamCut("the stream stopped in the middle of a chunk") from error
        finally:
            writer.close()

    return body(), length is not None


def http_station(url: str) -> Opener:
    async def stream(stopped: asyncio.Event, read: int) -> AsyncIterator[bytes]:
        chunks, on_demand = await http_body(url)
        async for packet in skipping(ogg_opus_packets(chunks), read if on_demand else 0):
            yield packet

    return stream


def file_station(stopped: asyncio.Event, read: int) -> AsyncIterator[bytes] | Iterator[bytes]:
    return skipping(ogg_opus_packets(MELODY), read) if MELODY.exists() else silence(100)


def stations() -> dict[str, Opener]:
    known: dict[str, Opener] = {"melodie": file_station, "silence": lambda stopped, read: silence(100)}
    for entry in os.environ.get("RCORD_RADIO_STATIONS", "").split(";"):
        name, _, url = (part.strip() for part in entry.partition("="))
        if name and re.match(r"https?://", url):
            known[name] = http_station(url)
    return known


STATIONS = stations()
STATION_LABELS = {"melodie": "Mélodie (fichier Ogg Opus)", "silence": "Silence (2 secondes)"}
STREAM_RETRIES = 3
VOICE_REFUSALS = {
    40087: "il lui faut voir le salon, s'y connecter et y parler",
    40088: "trop de robots sont déjà en vocal",
    40032: "le salon est plein",
}


def station_label(name: str) -> str:
    return STATION_LABELS.get(name, f"{name} (flux HTTP)")


@dataclass
class Playing:
    channel_id: str
    station: str
    stopped: asyncio.Event = field(default_factory=asyncio.Event)


@dataclass
class StreamState:
    read: int = 0
    error: BaseException | None = None


async def guarded(source: AsyncIterator[bytes] | Iterator[bytes], state: StreamState) -> AsyncIterator[bytes]:
    try:
        if isinstance(source, AsyncIterator):
            async for packet in source:
                state.read += 1
                yield packet
        else:
            for packet in source:
                state.read += 1
                yield packet
    except (OSError, ValueError, VoiceError, TimeoutError) as error:
        state.error = error


async def announce(interaction: Interaction, text: str) -> None:
    try:
        await interaction.follow_up(text)
    except InteractionExpiredError:
        await bot.send_message(interaction.channel_id, text)


class MusicCog(Cog):
    name = "music"

    def __init__(self) -> None:
        super().__init__()
        self.playing: dict[str, Playing] = {}

    radio = slash_group(
        SlashCommandBuilder("radio", "Radio du serveur")
        .add_subcommand(
            SubcommandBuilder("jouer", "Joue une station dans un salon vocal")
            .add_string_option("station", "Station", autocomplete=True)
            .add_channel_option("salon", "Salon vocal (par défaut, le vôtre)")
        )
        .add_subcommand(SubcommandBuilder("stop", "Arrête la lecture en cours"))
        .add_subcommand(SubcommandBuilder("quitter", "Quitte le salon vocal"))
    )

    @radio.autocomplete("station")
    async def stations(self, interaction: Interaction) -> None:
        typed = interaction.focused[1].lower() if interaction.focused else ""
        await interaction.autocomplete(
            [{"name": station_label(name), "value": name} for name in STATIONS if typed in name or typed in station_label(name).lower()]
        )

    @radio.subcommand("jouer")
    async def play(self, interaction: Interaction) -> None:
        station = interaction.get_string("station") or "melodie"
        opener = STATIONS.get(station)
        if opener is None:
            await interaction.reply_ephemeral(f"Station introuvable : « {station} ». Stations disponibles : {', '.join(STATIONS)}.")
            return
        channel_id = interaction.get_channel_id("salon") or bot.cache.voice_channel_of(interaction.guild_id, interaction.user["id"])
        if channel_id is None:
            await interaction.reply_ephemeral("Rejoignez un salon vocal ou indiquez-en un avec l'option salon.")
            return
        try:
            channel: Channel | None = await bot.cache.channel(channel_id)
        except NotFoundError:
            channel = None
        if channel is None or channel["guild_id"] != interaction.guild_id or channel["kind"] != "voice":
            await interaction.reply_ephemeral(f"<#{channel_id}> n'est pas un salon vocal.")
            return
        busy = self.playing.get(interaction.guild_id)
        if busy is not None:
            await interaction.reply_ephemeral(f"La radio joue déjà « {busy.station} » dans <#{busy.channel_id}>. Utilisez /radio stop pour l'arrêter.")
            return
        playing = Playing(channel_id, station)
        self.playing[interaction.guild_id] = playing
        try:
            await interaction.defer()
            try:
                connection = await bot.join_voice(interaction.guild_id, channel_id)
            except VoiceError as error:
                reason = VOICE_REFUSALS.get(error.code or 0, "connexion refusée")
                await interaction.edit_reply(f"Le robot ne peut pas rejoindre <#{channel_id}> : {reason}.")
                return
            await interaction.edit_reply(f"Lecture de « {station} » dans <#{channel_id}>.")
            outcome = await self.stream(connection, playing, opener)
            self.release(interaction.guild_id, playing)
            await announce(interaction, outcome)
        finally:
            self.release(interaction.guild_id, playing)

    def release(self, guild_id: str, playing: Playing) -> None:
        if self.playing.get(guild_id) is playing:
            del self.playing[guild_id]

    async def stream(self, connection: VoiceConnection, playing: Playing, opener: Opener) -> str:
        frames = read = cuts = failures = 0
        while True:
            if playing.stopped.is_set():
                return f"Lecture arrêtée : « {playing.station} » après {frames} trame(s)."
            state = StreamState()
            result = await connection.play(guarded(opener(playing.stopped, read), state), stop=playing.stopped)
            frames += result.sent
            read += state.read
            if playing.stopped.is_set():
                return f"Lecture arrêtée : « {playing.station} » après {frames} trame(s)."
            if result.aborted:
                return f"Lecture interrompue : le robot a quitté <#{playing.channel_id}>."
            if state.error is None:
                caught = f", {cuts} coupure(s) du flux rattrapée(s)" if cuts else ""
                return f"Lecture terminée : « {playing.station} », {frames} trame(s){caught}."
            failures = 1 if state.read > 0 else failures + 1
            if failures > STREAM_RETRIES:
                return f"Flux coupé : « {playing.station} » ne répond plus après {frames} trame(s)."
            if state.read > 0:
                cuts += 1
            try:
                await asyncio.wait_for(playing.stopped.wait(), 0.5 * 2 ** (failures - 1))
            except TimeoutError:
                pass

    @radio.subcommand("stop")
    async def stop(self, interaction: Interaction) -> None:
        playing = self.playing.get(interaction.guild_id)
        if playing is None:
            await interaction.reply_ephemeral("Aucune lecture en cours sur ce serveur.")
            return
        playing.stopped.set()
        await interaction.reply_ephemeral("Lecture arrêtée.")

    @radio.subcommand("quitter")
    async def leave(self, interaction: Interaction) -> None:
        playing = self.playing.get(interaction.guild_id)
        if playing is not None:
            playing.stopped.set()
        left = bot.voice_connection(interaction.guild_id) is not None and await bot.leave_voice(interaction.guild_id)
        await interaction.reply_ephemeral("Le robot quitte le salon vocal." if left else "Le robot n'est pas en vocal.")


@bot.commands.on_error
async def report(error: BaseException, interaction: Interaction) -> None:
    age = int(time.time() * 1000) - snowflake_time(interaction.id)
    print(f"[communauté] /{interaction.command_name or interaction.custom_id} ({age} ms après l'interaction) : {error}", file=sys.stderr, flush=True)


def rate_limited(event: RateLimitEvent) -> None:
    print(f"[communauté] limite de débit sur {event.method} {event.path} : pause de {round(event.wait * 1000)} ms", file=sys.stderr, flush=True)


async def main() -> None:
    print("Exemple léger du SDK. Pour un robot communautaire complet et maintenu (modération, niveaux, économie, musique, tickets, jeux), voyez bots/nex-rcord/ dans le dépôt rcord.", flush=True)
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
