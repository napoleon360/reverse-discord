from __future__ import annotations

from rcord_bot import ActionRowBuilder, ButtonBuilder, Colors, EmbedBuilder, Intents, NotFoundError, Permissions

from ..core.commands import Args, Command, Context, Param
from ..core.errors import InvalidArgument, MissingPermissions, NexError
from ..core.host import Host
from ..core.i18n import fill
from ..core.parsers import format_thresholds, parse_thresholds
from ..core.permissions import names_of, top_position
from ..core.sanctions import KIND_PERMISSIONS, TEMPLATE_MAX, validate_template

NAME = "config"
MANAGE_GUILD = Permissions.MANAGE_GUILD
PREFIX_MAX = 5
PREFIX_FORBIDDEN = frozenset("@<>#`\\*_~|/:")
MODERATOR_ROLES_MAX = 10
TEMPLATE_RESET = frozenset({"defaut", "default", "reset", "aucun"})
PROVIDER_VARIABLES = {"deepl": "NEX_DEEPL_KEY", "libretranslate": "NEX_LIBRETRANSLATE_URL"}
MODULES: tuple[tuple[str, int], ...] = (
    ("diagnostic.warn", Permissions.MODERATE_MEMBERS),
    ("diagnostic.kick", Permissions.KICK_MEMBERS),
    ("diagnostic.ban", Permissions.BAN_MEMBERS),
    ("diagnostic.clear", Permissions.MANAGE_MESSAGES),
    ("diagnostic.lock", Permissions.MANAGE_ROLES),
    ("diagnostic.slowmode", Permissions.MANAGE_CHANNELS),
)
OK_MARK = chr(0x2705)
WARN_MARK = chr(0x26A0) + chr(0xFE0F)


class ConfigCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = host.services.store

    def _sample(self, ctx: Context) -> dict[str, object]:
        return {
            "serveur": ctx.t("config.sample_server"),
            "action": ctx.t("actions.timeout"),
            "raison": ctx.t("config.sample_reason"),
            "duree": "1 h",
            "moderateur": ctx.t("config.sample_moderator"),
            "membre": ctx.t("config.sample_member"),
        }

    async def view(self, ctx: Context, args: Args) -> None:
        settings = self.store.settings(ctx.guild_id)
        none = ctx.t("config.none")
        embed = EmbedBuilder(ctx.t("config.view_title"), color=Colors.BLURPLE)
        embed.add_field(ctx.t("config.field_prefix"), f"`{settings.prefix}`", True)
        embed.add_field(ctx.t("config.field_language"), ctx.t(f"language.names.{settings.locale}"), True)
        embed.add_field(ctx.t("config.field_logs"), f"<#{settings.log_channel_id}>" if settings.log_channel_id else none, True)
        embed.add_field(ctx.t("config.field_thresholds"), format_thresholds(list(settings.thresholds)) or none, False)
        expiry = ctx.t("config.expiry_never") if settings.warn_expiry_days == 0 else ctx.t("config.expiry_days", days=settings.warn_expiry_days)
        embed.add_field(ctx.t("config.field_expiry"), expiry, True)
        embed.add_field(ctx.t("config.field_dm"), ctx.t("config.on" if settings.sanction_dm else "config.off"), True)
        template = settings.sanction_dm_template
        embed.add_field(ctx.t("config.field_template"), template if template else ctx.t("config.template_default"), False)
        roles = " ".join(f"<@&{role}>" for role in settings.moderator_roles)
        embed.add_field(ctx.t("config.field_roles"), roles or none, False)
        available = ", ".join(self.services.translation.available) or none
        provider = none if settings.translation_provider == "none" else settings.translation_provider
        embed.add_field(ctx.t("config.field_translation"), ctx.t("config.translation_value", provider=provider, available=available), False)
        embed.add_field(ctx.t("config.field_cases"), str(self.store.last_case_number(ctx.guild_id)), True)
        await ctx.answer(embeds=[embed], ephemeral=True)

    async def logs(self, ctx: Context, args: Args) -> None:
        channel = args.channel("salon")
        if channel is None:
            self.store.update_settings(ctx.guild_id, log_channel_id=None)
            await ctx.answer(ctx.t("config.logs_disabled"), ephemeral=True)
            return
        try:
            found = await self.host.bot.cache.channel(channel)
        except NotFoundError as error:
            raise InvalidArgument("config.channel_foreign") from error
        if found["guild_id"] != ctx.guild_id:
            raise InvalidArgument("config.channel_foreign")
        if found["kind"] != "text":
            raise InvalidArgument("config.channel_not_text")
        lacking = await self.services.access.bot_missing(ctx.guild_id, Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES, channel)
        if lacking:
            raise MissingPermissions(lacking, for_bot=True, channel=True)
        self.store.update_settings(ctx.guild_id, log_channel_id=channel)
        await ctx.answer(ctx.t("config.logs_set", channel=f"<#{channel}>"), ephemeral=True)

    async def prefix(self, ctx: Context, args: Args) -> None:
        value = (args.text("valeur") or "").strip()
        if not 1 <= len(value) <= PREFIX_MAX or any(char.isspace() or char in PREFIX_FORBIDDEN for char in value):
            raise InvalidArgument("config.prefix_invalid", maximum=PREFIX_MAX)
        self.store.update_settings(ctx.guild_id, prefix=value)
        await ctx.answer(ctx.t("config.prefix_set", prefix=value), ephemeral=True)

    async def language(self, ctx: Context, args: Args) -> None:
        locale = args.text("langue") or "fr"
        self.store.update_settings(ctx.guild_id, locale=locale)
        ctx.locale = self.services.locale_for(ctx.guild_id, ctx.author_id)
        await ctx.answer(ctx.t("config.language_set", language=ctx.t(f"language.names.{locale}")), ephemeral=True)

    async def thresholds(self, ctx: Context, args: Args) -> None:
        parsed = parse_thresholds(args.text("valeur") or "")
        self.store.set_thresholds(ctx.guild_id, parsed)
        lines = [ctx.t("config.thresholds_set", value=format_thresholds(parsed) or ctx.t("config.none"))]
        needed = 0
        for entry in parsed:
            needed |= KIND_PERMISSIONS[entry.action]
        lacking = await self.services.access.bot_missing(ctx.guild_id, needed) if needed else 0
        if lacking:
            lines.append(WARN_MARK + " " + ctx.t("config.thresholds_bot_lacks", permissions=", ".join(ctx.t(f"permissions.{name}") for name in names_of(lacking))))
        await ctx.answer("\n".join(lines), ephemeral=True)

    async def expiry(self, ctx: Context, args: Args) -> None:
        days = args.integer("jours")
        if days is None:
            raise InvalidArgument("errors.out_of_range", name="jours", low=0, high=3650)
        self.store.update_settings(ctx.guild_id, warn_expiry_days=days)
        key = "config.expiry_set_never" if days == 0 else "config.expiry_set"
        await ctx.answer(ctx.t(key, days=days), ephemeral=True)

    async def dm(self, ctx: Context, args: Args) -> None:
        enabled = args.boolean("actif")
        if enabled is None:
            raise InvalidArgument("errors.bad_choice", value="", choices="on, off")
        self.store.update_settings(ctx.guild_id, sanction_dm=enabled)
        await ctx.answer(ctx.t("config.dm_on" if enabled else "config.dm_off"), ephemeral=True)

    async def template(self, ctx: Context, args: Args) -> None:
        raw = (args.text("texte") or "").strip()
        if raw.lower() in TEMPLATE_RESET:
            self.store.update_settings(ctx.guild_id, sanction_dm_template=None)
            await ctx.answer(ctx.t("config.template_reset"), ephemeral=True)
            return
        cleaned = validate_template(raw)
        self.store.update_settings(ctx.guild_id, sanction_dm_template=cleaned)
        await ctx.answer(ctx.t("config.template_set", preview=fill(cleaned, self._sample(ctx))), ephemeral=True)

    async def role_add(self, ctx: Context, args: Args) -> None:
        role_id = args.role("role")
        roles = await self.services.access.guilds.roles(ctx.guild_id)
        if role_id is None or role_id == ctx.guild_id or all(role["id"] != role_id for role in roles):
            raise InvalidArgument("config.role_invalid")
        if len(self.store.settings(ctx.guild_id).moderator_roles) >= MODERATOR_ROLES_MAX:
            raise InvalidArgument("config.roles_full", maximum=MODERATOR_ROLES_MAX)
        if not self.store.add_moderator_role(ctx.guild_id, role_id):
            raise InvalidArgument("config.role_already")
        await ctx.answer(ctx.t("config.role_added", role=f"<@&{role_id}>"), ephemeral=True)

    async def role_remove(self, ctx: Context, args: Args) -> None:
        role_id = args.role("role")
        if role_id is None or not self.store.remove_moderator_role(ctx.guild_id, role_id):
            raise InvalidArgument("config.role_not_listed")
        await ctx.answer(ctx.t("config.role_removed", role=f"<@&{role_id}>"), ephemeral=True)

    async def translation(self, ctx: Context, args: Args) -> None:
        provider = args.text("fournisseur") or "aucun"
        hub = self.services.translation
        if provider == "aucun":
            self.store.update_settings(ctx.guild_id, translation_provider="none")
            await ctx.answer(ctx.t("translation.disabled"), ephemeral=True)
            return
        if provider not in hub.available:
            raise InvalidArgument("translation.not_configured", provider=provider, variable=PROVIDER_VARIABLES.get(provider, provider))
        self.store.update_settings(ctx.guild_id, translation_provider=provider)
        await ctx.answer(ctx.t("translation.enabled", provider=ctx.t(f"translation.names.{provider}"), host=hub.host(provider) or provider), ephemeral=True)

    def _erase_buttons(self, ctx: Context, final: bool) -> list[ActionRowBuilder]:
        go = ButtonBuilder.danger("nex:erase:confirm", ctx.t("config.erase_confirm")) if final else ButtonBuilder.primary("nex:erase:step", ctx.t("config.erase_continue"))
        return [ActionRowBuilder(go, ButtonBuilder.secondary("nex:erase:cancel", ctx.t("config.erase_cancel")))]

    async def erase(self, ctx: Context, args: Args) -> None:
        await ctx.answer(ctx.t("config.erase_first"), components=self._erase_buttons(ctx, False), ephemeral=True)

    async def _owner(self, ctx: Context) -> None:
        if not await self.services.access.is_owner(ctx.guild_id, ctx.author_id):
            raise NexError("errors.owner_only")

    async def erase_step(self, ctx: Context, parts: list[str]) -> None:
        await self._owner(ctx)
        await ctx.update(ctx.t("config.erase_second"), components=self._erase_buttons(ctx, True))

    async def erase_confirm(self, ctx: Context, parts: list[str]) -> None:
        await self._owner(ctx)
        self.store.erase_guild(ctx.guild_id)
        ctx.locale = self.services.locale_for(ctx.guild_id, ctx.author_id)
        await ctx.update(ctx.t("config.erased"), components=[])

    async def erase_cancel(self, ctx: Context, parts: list[str]) -> None:
        await self._owner(ctx)
        await ctx.update(ctx.t("config.erase_cancelled"), components=[])

    async def diagnostic(self, ctx: Context, args: Args) -> None:
        access = self.services.access
        settings = self.store.settings(ctx.guild_id)
        lines: list[str] = []
        for key, bits in MODULES:
            lacking = await access.bot_missing(ctx.guild_id, bits)
            if lacking:
                lines.append(f"{WARN_MARK} {ctx.t(key)} : {ctx.t('diagnostic.missing', permissions=', '.join(ctx.t(f'permissions.{name}') for name in names_of(lacking)))}")
            else:
                lines.append(f"{OK_MARK} {ctx.t(key)}")
        if settings.log_channel_id is None:
            lines.append(f"{WARN_MARK} {ctx.t('diagnostic.logs_missing')}")
        else:
            lacking = await access.bot_missing(ctx.guild_id, Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES, settings.log_channel_id)
            mark = WARN_MARK if lacking else OK_MARK
            lines.append(f"{mark} {ctx.t('diagnostic.logs_blocked' if lacking else 'diagnostic.logs_ok', channel=f'<#{settings.log_channel_id}>')}")
        for entry in settings.thresholds:
            if await access.bot_missing(ctx.guild_id, KIND_PERMISSIONS[entry.action]):
                lines.append(f"{WARN_MARK} {ctx.t('diagnostic.threshold_blocked', rule=entry.render())}")
        roles = await access.guilds.roles(ctx.guild_id)
        bot_standing = await access.standing(ctx.guild_id, access.guilds.bot_id)
        bot_top = top_position(bot_standing.role_ids, roles, ctx.guild_id)
        above = [role["name"] for role in sorted(roles, key=lambda role: -role["position"]) if role["id"] != ctx.guild_id and role["position"] >= bot_top and role["id"] not in bot_standing.role_ids]
        if above:
            lines.append(f"{WARN_MARK} {ctx.t('diagnostic.roles_above', roles=', '.join(above[:15]))}")
        else:
            lines.append(f"{OK_MARK} {ctx.t('diagnostic.hierarchy_ok')}")
        intents = self.host.intents()
        if not intents & Intents.MESSAGE_CONTENT:
            lines.append(f"{WARN_MARK} {ctx.t('diagnostic.no_message_content')}")
        if not intents & Intents.GUILD_MEMBERS:
            lines.append(f"{WARN_MARK} {ctx.t('diagnostic.no_guild_members')}")
        if settings.translation_provider != "none" and settings.translation_provider not in self.services.translation.available:
            lines.append(f"{WARN_MARK} {ctx.t('diagnostic.translation_gone', provider=settings.translation_provider)}")
        embed = EmbedBuilder(ctx.t("diagnostic.title"), "\n".join(lines), Colors.BLURPLE)
        await ctx.answer(embeds=[embed], ephemeral=True)


def setup(host: Host) -> None:
    cog = ConfigCog(host)
    registry = host.registry
    guard = (MANAGE_GUILD,)
    registry.add(Command(("config", "voir"), cog.view, permissions=guard))
    registry.add(Command(("config", "logs"), cog.logs, (Param("salon", "channel"),), permissions=guard))
    registry.add(Command(("config", "prefixe"), cog.prefix, (Param("valeur", "word", required=True, max_length=PREFIX_MAX),), permissions=guard))
    registry.add(Command(("config", "langue"), cog.language, (Param("langue", "word", required=True, choices=("fr", "en")),), permissions=guard))
    registry.add(Command(("config", "traduction"), cog.translation, (Param("fournisseur", "word", required=True, choices=("aucun", "deepl", "libretranslate")),), permissions=guard))
    registry.add(Command(("config", "effacer-donnees"), cog.erase, permissions=guard, owner_only=True, cooldown=30.0))
    registry.add(Command(("config", "diagnostic"), cog.diagnostic, permissions=guard, cooldown=10.0))
    registry.add(Command(("config", "moderation", "paliers"), cog.thresholds, (Param("valeur", "text", required=True, max_length=300),), permissions=guard))
    registry.add(Command(("config", "moderation", "expiration"), cog.expiry, (Param("jours", "integer", required=True, min_value=0, max_value=3650),), permissions=guard))
    registry.add(Command(("config", "moderation", "mp"), cog.dm, (Param("actif", "boolean", required=True),), permissions=guard))
    registry.add(Command(("config", "moderation", "modele"), cog.template, (Param("texte", "text", required=True, max_length=TEMPLATE_MAX),), permissions=guard))
    registry.add(Command(("config", "moderation", "role-ajouter"), cog.role_add, (Param("role", "role", required=True),), permissions=guard))
    registry.add(Command(("config", "moderation", "role-retirer"), cog.role_remove, (Param("role", "role", required=True),), permissions=guard))
    registry.route("erase:step", cog.erase_step)
    registry.route("erase:confirm", cog.erase_confirm)
    registry.route("erase:cancel", cog.erase_cancel)
