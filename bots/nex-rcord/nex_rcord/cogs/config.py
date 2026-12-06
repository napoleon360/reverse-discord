from __future__ import annotations

from typing import Final

from rcord_bot import EmbedBuilder, Intents, NotFoundError, Permissions

from ..core.commands import Args, Command, Context, Param
from ..core.errors import InvalidArgument, MissingPermissions, NexError
from ..core.host import Host
from ..core.i18n import fill
from ..core.parsers import format_thresholds, parse_thresholds, truncate
from ..core.permissions import GRANT_ROLES, names_of, top_position
from ..core.sanctions import KIND_PERMISSIONS, TEMPLATE_MAX, validate_template
from ..core.sections import MENU_GROUPS, SECTION_GROUPS
from ..core.store import GuildSettings
from ..core.birthday_store import BirthdayStore
from ..core.suggestion_store import SuggestionStore
from ..core.tempvoice_gaps import gap_text, tempvoice_gaps
from ..core.tempvoice_store import TempVoiceStore
from ..core.ticket_store import TicketStore
from ..core.welcome_store import WelcomeStore
from ..core.xp_store import XpStore
from ..ui import (
    CATEGORY_EMOJIS,
    Choice,
    Field,
    Panel,
    back_button,
    button,
    buttons,
    card,
    category_color,
    channel_menu,
    clip,
    confirm,
    lines,
    menu,
    modal,
    notice,
    role_menu,
    success,
    text_field,
)

NAME = "config"
MANAGE_GUILD = Permissions.MANAGE_GUILD
MODERATOR_ROLES_MAX = 10
EXPIRY_MAX = 3650
THRESHOLDS_TEXT_MAX = 300
TEMPLATE_RESET = frozenset({"defaut", "default", "reset", "aucun"})
PROVIDER_VARIABLES = {"deepl": "NEX_DEEPL_KEY", "libretranslate": "NEX_LIBRETRANSLATE_URL"}
PROVIDERS: Final[tuple[str, ...]] = ("aucun", "deepl", "libretranslate")
MODULES: tuple[tuple[str, int], ...] = (
    ("diagnostic.warn", Permissions.MODERATE_MEMBERS),
    ("diagnostic.kick", Permissions.KICK_MEMBERS),
    ("diagnostic.ban", Permissions.BAN_MEMBERS),
    ("diagnostic.clear", Permissions.MANAGE_MESSAGES),
    ("diagnostic.lock", Permissions.MANAGE_ROLES),
    ("diagnostic.slowmode", Permissions.MANAGE_CHANNELS),
    ("diagnostic.automod", Permissions.MANAGE_MESSAGES),
    ("diagnostic.antinuke", Permissions.VIEW_AUDIT_LOG | GRANT_ROLES),
    ("diagnostic.autoroles", GRANT_ROLES),
    ("diagnostic.levels", GRANT_ROLES | Permissions.ATTACH_FILES),
    ("diagnostic.music", Permissions.CONNECT | Permissions.SPEAK),
    ("diagnostic.tickets", Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES | Permissions.ATTACH_FILES),
    ("diagnostic.giveaways", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES),
    ("diagnostic.events", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES),
    ("diagnostic.suggestions", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES),
    ("diagnostic.birthdays", GRANT_ROLES | Permissions.SEND_MESSAGES),
    ("diagnostic.fun", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES),
    ("diagnostic.custom", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES),
    ("diagnostic.stats", Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES),
    ("diagnostic.themes", Permissions.MANAGE_GUILD | Permissions.MANAGE_CHANNELS),
)
FIELD_VALUE_MAX: Final = 1024
NL: Final = chr(10)
OK_MARK = chr(0x2705)
WARN_MARK = chr(0x26A0) + chr(0xFE0F)
INFO_MARK = chr(0x2139) + chr(0xFE0F)
IDLE_MARK = chr(0x26AA)
SECTIONS: Final[tuple[str, ...]] = ("logs", "langue", "sanctions", "roles", "traduction", "diagnostic", "donnees")
SECTION_EMOJIS: Final[dict[str, str]] = {
    "logs": "\U0001F4CB",
    "langue": "\U0001F310",
    "sanctions": CATEGORY_EMOJIS["moderation"],
    "roles": "\U0001F465",
    "traduction": "\U0001F524",
    "diagnostic": "\U0001FA7A",
    "donnees": "\U0001F5D1️",
}


def line_fields(ctx: Context, name: str, items: list[str]) -> list[Field]:
    groups: list[list[str]] = [[]]
    for item in items:
        line = clip(item, FIELD_VALUE_MAX)
        if groups[-1] and len(NL.join([*groups[-1], line])) > FIELD_VALUE_MAX:
            groups.append([])
        groups[-1].append(line)
    return [Field(name if index == 0 else ctx.t("diagnostic.more", name=name), NL.join(group) or ctx.t("config.none")) for index, group in enumerate(groups)]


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

    def _title(self, ctx: Context, section: str) -> str:
        return f"{SECTION_EMOJIS[section]} {ctx.t(f'config.sections.{section}')}"

    def _logs_value(self, ctx: Context, settings: GuildSettings) -> str:
        return f"<#{settings.log_channel_id}>" if settings.log_channel_id else ctx.t("config.logs_off")

    def _expiry_value(self, ctx: Context, settings: GuildSettings) -> str:
        return ctx.t("config.expiry_never") if settings.warn_expiry_days == 0 else ctx.t("config.expiry_days", days=settings.warn_expiry_days)

    def _translation_value(self, ctx: Context, settings: GuildSettings) -> str:
        provider = settings.translation_provider
        return ctx.t("config.translation_off") if provider == "none" else ctx.t(f"translation.names.{provider}")

    def _roles_value(self, ctx: Context, settings: GuildSettings) -> str:
        return " ".join(f"<@&{role}>" for role in settings.moderator_roles) or ctx.t("config.none")

    def home(self, ctx: Context) -> Panel:
        settings = self.store.settings(ctx.guild_id)
        sanctions = lines(
            ctx.t("config.summary_thresholds", count=len(settings.thresholds)),
            ctx.t("config.summary_expiry", value=self._expiry_value(ctx, settings)),
            ctx.t("config.summary_dm", value=ctx.t("config.enabled" if settings.sanction_dm else "config.disabled")),
        )
        fields = [
            Field(self._title(ctx, "logs"), self._logs_value(ctx, settings), True),
            Field(self._title(ctx, "langue"), ctx.t(f"language.names.{settings.locale}"), True),
            Field(self._title(ctx, "traduction"), self._translation_value(ctx, settings), True),
            Field(self._title(ctx, "sanctions"), sanctions, True),
            Field(self._title(ctx, "roles"), self._roles_value(ctx, settings), True),
        ]
        for group in SECTION_GROUPS:
            grouped = self.host.sections.of_group(group)
            if grouped:
                summary = "\n".join(f"{entry.emoji} {ctx.t(f'config.sections.{entry.name}')} : {entry.summary(ctx)}" for entry in grouped)
                fields.append(Field(f"{CATEGORY_EMOJIS[group]} {ctx.t(f'config.groups.{group}')}", summary))
        embed = card(ctx.t("config.home_title"), color=category_color("config"), description=ctx.t("config.home_intro"), fields=fields, footer=ctx.t("config.cases_footer", count=self.store.last_case_number(ctx.guild_id)))
        choices = [Choice(ctx.t(f"config.sections.{section}"), section, description=ctx.t(f"config.blurb.{section}"), emoji=SECTION_EMOJIS[section]) for section in SECTIONS]
        for extra in self.host.sections.outside(*MENU_GROUPS):
            choices.append(Choice(ctx.t(f"config.sections.{extra.name}"), extra.name, description=ctx.t(f"config.blurb.{extra.name}"), emoji=extra.emoji))
        rows = [menu(ctx.pid("cfg", "open"), ctx.t("config.pick_section"), choices)]
        for group in MENU_GROUPS:
            grouped = [Choice(ctx.t(f"config.sections.{extra.name}"), extra.name, description=ctx.t(f"config.blurb.{extra.name}"), emoji=extra.emoji) for extra in self.host.sections.of_group(group)]
            if grouped:
                rows.append(menu(ctx.pid("cfg", group), ctx.t(f"config.pick_{group}"), grouped))
        return Panel([embed], rows)

    def _with_note(self, ctx: Context, note: str | None, panel: Panel) -> Panel:
        if not note:
            return panel
        return Panel([notice("success", ctx.t("config.saved"), note), *panel.embeds], panel.rows, panel.content)

    async def section(self, ctx: Context, name: str, note: str | None = None) -> Panel:
        settings = self.store.settings(ctx.guild_id)
        back = back_button(ctx.t, ctx.pid("cfg", "home"))
        color = category_color("config")
        if name == "logs":
            description = ctx.t("config.logs_on_text", channel=self._logs_value(ctx, settings)) if settings.log_channel_id else ctx.t("config.logs_off_text")
            embed = card(self._title(ctx, name), color=color, description=description)
            current = [settings.log_channel_id] if settings.log_channel_id else []
            picker = channel_menu(ctx.pid("cfg", "logs"), ctx.t("config.pick_logs"), kinds=("text",), current=current)
            off = button("secondary", ctx.pid("cfg", "logsoff"), ctx.t("config.logs_disable")) if settings.log_channel_id else None
            panel = Panel([embed], [picker]).with_rows(buttons(off, back))
        elif name == "langue":
            embed = card(self._title(ctx, name), color=color, description=ctx.t("config.language_text", language=ctx.t(f"language.names.{settings.locale}")))
            choices = [Choice(ctx.t(f"language.names.{code}").capitalize(), code, default=code == settings.locale) for code in ("fr", "en")]
            panel = Panel([embed], [menu(ctx.pid("cfg", "lang"), ctx.t("config.pick_language"), choices)]).with_rows(buttons(back))
        elif name == "sanctions":
            template = settings.sanction_dm_template
            fields = [
                Field(ctx.t("config.field_thresholds"), format_thresholds(list(settings.thresholds)) or ctx.t("config.thresholds_none")),
                Field(ctx.t("config.field_expiry"), self._expiry_value(ctx, settings), True),
                Field(ctx.t("config.field_dm"), ctx.t("config.enabled" if settings.sanction_dm else "config.disabled"), True),
                Field(ctx.t("config.field_template"), truncate(template, 900) if template else ctx.t("config.template_default")),
            ]
            embed = card(self._title(ctx, name), color=color, description=ctx.t("config.sanctions_text"), fields=fields)
            first = buttons(
                button("primary", ctx.pid("cfg", "thr"), ctx.t("config.edit_thresholds")),
                button("primary", ctx.pid("cfg", "exp"), ctx.t("config.edit_expiry")),
                button("secondary", ctx.pid("cfg", "dm"), ctx.t("config.dm_turn_off" if settings.sanction_dm else "config.dm_turn_on")),
            )
            second = buttons(
                button("primary", ctx.pid("cfg", "tpl"), ctx.t("config.edit_template")),
                button("secondary", ctx.pid("cfg", "tplreset"), ctx.t("config.template_reset_button")) if template else None,
                back,
            )
            panel = Panel([embed]).with_rows(first, second)
        elif name == "roles":
            embed = card(self._title(ctx, name), color=color, description=ctx.t("config.roles_text", maximum=MODERATOR_ROLES_MAX), fields=[Field(ctx.t("config.field_roles"), self._roles_value(ctx, settings))])
            picker = role_menu(ctx.pid("cfg", "roles"), ctx.t("config.pick_roles"), current=settings.moderator_roles, min_values=0, max_values=MODERATOR_ROLES_MAX)
            panel = Panel([embed], [picker]).with_rows(buttons(back))
        elif name == "traduction":
            hub = self.services.translation
            current = "aucun" if settings.translation_provider == "none" else settings.translation_provider
            choices = [
                Choice(
                    ctx.t("config.translation_off") if provider == "aucun" else ctx.t(f"translation.names.{provider}"),
                    provider,
                    description=None if provider == "aucun" else ctx.t("config.provider_ready" if provider in hub.available else "config.provider_missing"),
                    default=provider == current,
                )
                for provider in PROVIDERS
            ]
            embed = card(self._title(ctx, name), color=color, description=ctx.t("config.translation_text", value=self._translation_value(ctx, settings)))
            panel = Panel([embed], [menu(ctx.pid("cfg", "tr"), ctx.t("config.pick_translation"), choices)]).with_rows(buttons(back))
        elif name == "diagnostic":
            embed = await self.diagnostic_embed(ctx)
            panel = Panel([embed]).with_rows(buttons(button("secondary", ctx.pid("cfg", "open", "diagnostic"), ctx.t("config.refresh")), back))
        else:
            embed = card(self._title(ctx, "donnees"), color=category_color("config"), description=ctx.t("config.data_text"))
            panel = Panel([embed]).with_rows(buttons(button("danger", ctx.pid("erase", "step"), ctx.t("config.erase_open")), back))
        return self._with_note(ctx, note, panel)

    async def view(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.home(ctx))

    async def _require(self, ctx: Context) -> None:
        await ctx.require(MANAGE_GUILD)

    async def go_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(self.home(ctx))

    async def open_section(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        values = [] if ctx.interaction is None else ctx.interaction.values
        wanted = parts[0] if parts else (values[0] if values else "")
        extra = self.host.sections.get(wanted)
        if extra is not None:
            await ctx.replace(await extra.build(ctx, None))
            return
        await ctx.replace(await self.section(ctx, wanted if wanted in SECTIONS else "logs"))

    async def set_logs(self, ctx: Context, channel: str | None) -> str:
        if channel is None:
            self.store.update_settings(ctx.guild_id, log_channel_id=None)
            return ctx.t("config.logs_disabled")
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
        return ctx.t("config.logs_set", channel=f"<#{channel}>")

    def set_language(self, ctx: Context, locale: str) -> str:
        if locale not in ("fr", "en"):
            raise InvalidArgument("errors.bad_choice", value=locale, choices="fr, en")
        self.store.update_settings(ctx.guild_id, locale=locale)
        ctx.locale = self.services.locale_for(ctx.guild_id, ctx.author_id)
        return ctx.t("config.language_set", language=ctx.t(f"language.names.{locale}"))

    async def set_thresholds(self, ctx: Context, raw: str) -> str:
        parsed = parse_thresholds(raw)
        self.store.set_thresholds(ctx.guild_id, parsed)
        needed = 0
        for entry in parsed:
            needed |= KIND_PERMISSIONS[entry.action]
        lacking = await self.services.access.bot_missing(ctx.guild_id, needed) if needed else 0
        warning = None
        if lacking:
            warning = WARN_MARK + " " + ctx.t("config.thresholds_bot_lacks", permissions=", ".join(ctx.t(f"permissions.{name}") for name in names_of(lacking)))
        return lines(ctx.t("config.thresholds_set", value=format_thresholds(parsed) or ctx.t("config.thresholds_none")), warning)

    def set_expiry(self, ctx: Context, days: int) -> str:
        if not 0 <= days <= EXPIRY_MAX:
            raise InvalidArgument("errors.out_of_range", name=ctx.t("config.field_expiry"), low=0, high=EXPIRY_MAX)
        self.store.update_settings(ctx.guild_id, warn_expiry_days=days)
        return ctx.t("config.expiry_set_never" if days == 0 else "config.expiry_set", days=days)

    def set_dm(self, ctx: Context, enabled: bool) -> str:
        self.store.update_settings(ctx.guild_id, sanction_dm=enabled)
        return ctx.t("config.dm_on" if enabled else "config.dm_off")

    def set_template(self, ctx: Context, raw: str) -> str:
        cleaned = raw.strip()
        if not cleaned or cleaned.lower() in TEMPLATE_RESET:
            self.store.update_settings(ctx.guild_id, sanction_dm_template=None)
            return ctx.t("config.template_reset")
        valid = validate_template(cleaned)
        self.store.update_settings(ctx.guild_id, sanction_dm_template=valid)
        return ctx.t("config.template_set", preview=fill(valid, self._sample(ctx)))

    async def _known_role(self, ctx: Context, role_id: str | None) -> str:
        roles = await self.services.access.guilds.roles(ctx.guild_id)
        if role_id is None or role_id == ctx.guild_id or all(role["id"] != role_id for role in roles):
            raise InvalidArgument("config.role_invalid")
        return role_id

    async def set_roles(self, ctx: Context, wanted: list[str]) -> str:
        unique = list(dict.fromkeys(wanted))
        if len(unique) > MODERATOR_ROLES_MAX:
            raise InvalidArgument("config.roles_full", maximum=MODERATOR_ROLES_MAX)
        for role_id in unique:
            await self._known_role(ctx, role_id)
        current = self.store.settings(ctx.guild_id).moderator_roles
        for role_id in current:
            if role_id not in unique:
                self.store.remove_moderator_role(ctx.guild_id, role_id)
        for role_id in unique:
            if role_id not in current:
                self.store.add_moderator_role(ctx.guild_id, role_id)
        return ctx.t("config.roles_saved", count=len(unique))

    def set_translation(self, ctx: Context, provider: str) -> str:
        hub = self.services.translation
        if provider == "aucun":
            self.store.update_settings(ctx.guild_id, translation_provider="none")
            return ctx.t("translation.disabled")
        if provider not in PROVIDERS:
            raise InvalidArgument("errors.bad_choice", value=provider, choices=", ".join(PROVIDERS))
        if provider not in hub.available:
            raise InvalidArgument("translation.not_configured", provider=provider, variable=PROVIDER_VARIABLES.get(provider, provider))
        self.store.update_settings(ctx.guild_id, translation_provider=provider)
        return ctx.t("translation.enabled", provider=ctx.t(f"translation.names.{provider}"), host=hub.host(provider) or provider)

    async def _saved(self, ctx: Context, title_key: str, note: str) -> None:
        await ctx.show(success(ctx.t(title_key), note))

    async def logs(self, ctx: Context, args: Args) -> None:
        await self._saved(ctx, "config.saved", await self.set_logs(ctx, args.channel("salon")))

    async def language(self, ctx: Context, args: Args) -> None:
        await self._saved(ctx, "config.saved", self.set_language(ctx, args.text("langue") or "fr"))

    async def thresholds(self, ctx: Context, args: Args) -> None:
        await self._saved(ctx, "config.saved", await self.set_thresholds(ctx, args.text("valeur") or ""))

    async def expiry(self, ctx: Context, args: Args) -> None:
        days = args.integer("jours")
        if days is None:
            raise InvalidArgument("errors.out_of_range", name="jours", low=0, high=EXPIRY_MAX)
        await self._saved(ctx, "config.saved", self.set_expiry(ctx, days))

    async def dm(self, ctx: Context, args: Args) -> None:
        enabled = args.boolean("actif")
        if enabled is None:
            raise InvalidArgument("errors.bad_choice", value="", choices="oui, non")
        await self._saved(ctx, "config.saved", self.set_dm(ctx, enabled))

    async def template(self, ctx: Context, args: Args) -> None:
        await self._saved(ctx, "config.saved", self.set_template(ctx, args.text("texte") or ""))

    async def role_add(self, ctx: Context, args: Args) -> None:
        role_id = await self._known_role(ctx, args.role("role"))
        if len(self.store.settings(ctx.guild_id).moderator_roles) >= MODERATOR_ROLES_MAX:
            raise InvalidArgument("config.roles_full", maximum=MODERATOR_ROLES_MAX)
        if not self.store.add_moderator_role(ctx.guild_id, role_id):
            raise InvalidArgument("config.role_already")
        await self._saved(ctx, "config.saved", ctx.t("config.role_added", role=f"<@&{role_id}>"))

    async def role_remove(self, ctx: Context, args: Args) -> None:
        role_id = args.role("role")
        if role_id is None or not self.store.remove_moderator_role(ctx.guild_id, role_id):
            raise InvalidArgument("config.role_not_listed")
        await self._saved(ctx, "config.saved", ctx.t("config.role_removed", role=f"<@&{role_id}>"))

    async def translation(self, ctx: Context, args: Args) -> None:
        await self._saved(ctx, "config.saved", self.set_translation(ctx, args.text("fournisseur") or "aucun"))

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def _field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    async def panel_logs(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        note = await self.set_logs(ctx, picked[0] if picked else None)
        await ctx.replace(await self.section(ctx, "logs", note))

    async def panel_logs_off(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        note = await self.set_logs(ctx, None)
        await ctx.replace(await self.section(ctx, "logs", note))

    async def panel_language(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        note = self.set_language(ctx, picked[0] if picked else "fr")
        await ctx.replace(await self.section(ctx, "langue", note))

    async def panel_thresholds_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        current = format_thresholds(list(self.store.settings(ctx.guild_id).thresholds))
        field = text_field("valeur", ctx.t("config.field_thresholds"), placeholder=ctx.t("config.thresholds_placeholder"), max_length=THRESHOLDS_TEXT_MAX, required=False, value=current)
        await ctx.modal(modal(ctx.pid("cfg", "thrsave"), ctx.t("config.thresholds_title"), field))

    async def panel_thresholds_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        note = await self.set_thresholds(ctx, self._field(ctx, "valeur"))
        await ctx.replace(await self.section(ctx, "sanctions", note))

    async def panel_expiry_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        days = self.store.settings(ctx.guild_id).warn_expiry_days
        field = text_field("jours", ctx.t("config.expiry_label"), placeholder=ctx.t("config.expiry_placeholder"), max_length=4, value=str(days))
        await ctx.modal(modal(ctx.pid("cfg", "expsave"), ctx.t("config.expiry_title"), field))

    async def panel_expiry_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        raw = self._field(ctx, "jours").strip()
        if not raw.isdigit():
            raise InvalidArgument("errors.out_of_range", name=ctx.t("config.field_expiry"), low=0, high=EXPIRY_MAX)
        note = self.set_expiry(ctx, int(raw))
        await ctx.replace(await self.section(ctx, "sanctions", note))

    async def panel_dm(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        note = self.set_dm(ctx, not self.store.settings(ctx.guild_id).sanction_dm)
        await ctx.replace(await self.section(ctx, "sanctions", note))

    async def panel_template_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        current = self.store.settings(ctx.guild_id).sanction_dm_template
        field = text_field("texte", ctx.t("config.template_label"), placeholder=ctx.t("config.template_placeholder"), max_length=TEMPLATE_MAX, paragraph=True, required=False, value=current)
        await ctx.modal(modal(ctx.pid("cfg", "tplsave"), ctx.t("config.template_title"), field))

    async def panel_template_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        note = self.set_template(ctx, self._field(ctx, "texte"))
        await ctx.replace(await self.section(ctx, "sanctions", note))

    async def panel_template_reset(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        note = self.set_template(ctx, "")
        await ctx.replace(await self.section(ctx, "sanctions", note))

    async def panel_roles(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        note = await self.set_roles(ctx, self._picked(ctx))
        await ctx.replace(await self.section(ctx, "roles", note))

    async def panel_translation(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        note = self.set_translation(ctx, picked[0] if picked else "aucun")
        await ctx.replace(await self.section(ctx, "traduction", note))

    def _erase_panel(self, ctx: Context, final: bool) -> Panel:
        if final:
            return confirm(ctx.t, ctx.t("config.erase_title"), ctx.t("config.erase_second"), confirm_id=ctx.pid("erase", "confirm"), cancel_id=ctx.pid("erase", "cancel"), confirm_label=ctx.t("config.erase_confirm"))
        return confirm(ctx.t, ctx.t("config.erase_title"), ctx.t("config.erase_first"), confirm_id=ctx.pid("erase", "step2"), cancel_id=ctx.pid("erase", "cancel"), confirm_label=ctx.t("config.erase_continue"), tone="warning")

    async def erase(self, ctx: Context, args: Args) -> None:
        await ctx.show(self._erase_panel(ctx, False))

    async def _owner(self, ctx: Context) -> None:
        if not await self.services.access.is_owner(ctx.guild_id, ctx.author_id):
            raise NexError("errors.owner_only")

    async def erase_open(self, ctx: Context, parts: list[str]) -> None:
        await self._owner(ctx)
        await ctx.replace(self._erase_panel(ctx, False))

    async def erase_step(self, ctx: Context, parts: list[str]) -> None:
        await self._owner(ctx)
        await ctx.replace(self._erase_panel(ctx, True))

    async def erase_confirm(self, ctx: Context, parts: list[str]) -> None:
        await self._owner(ctx)
        self.store.erase_guild(ctx.guild_id)
        ctx.locale = self.services.locale_for(ctx.guild_id, ctx.author_id)
        await ctx.replace(success(ctx.t("config.erased_title"), ctx.t("config.erased")))

    async def erase_cancel(self, ctx: Context, parts: list[str]) -> None:
        panel = self.home(ctx)
        await ctx.replace(Panel([notice("info", ctx.t("config.erase_cancelled")), *panel.embeds], panel.rows))

    def configured_channels(self, guild_id: str) -> list[tuple[str, str]]:
        found: list[tuple[str, str]] = []
        settings = self.store.settings(guild_id)
        if settings.log_channel_id:
            found.append(("diagnostic.logs_channel", settings.log_channel_id))
        announce = XpStore(self.store).settings(guild_id).announce_channel_id
        if announce:
            found.append(("diagnostic.levels_channel", announce))
        suggestion = SuggestionStore(self.store).settings(guild_id).channel_id
        if suggestion:
            found.append(("diagnostic.suggestions_channel", suggestion))
        birthday = BirthdayStore(self.store).settings(guild_id).channel_id
        if birthday:
            found.append(("diagnostic.birthdays_channel", birthday))
        welcome = WelcomeStore(self.store).welcome(guild_id)
        if welcome.join_channel_id:
            found.append(("diagnostic.join_channel", welcome.join_channel_id))
        if welcome.leave_channel_id:
            found.append(("diagnostic.leave_channel", welcome.leave_channel_id))
        return found

    async def diagnostic_embed(self, ctx: Context) -> EmbedBuilder:
        access = self.services.access
        settings = self.store.settings(ctx.guild_id)
        checks: list[str] = []
        for key, bits in MODULES:
            lacking = await access.bot_missing(ctx.guild_id, bits)
            if lacking:
                checks.append(f"{WARN_MARK} {ctx.t(key)} : {ctx.t('diagnostic.missing', permissions=', '.join(ctx.t(f'permissions.{name}') for name in names_of(lacking)))}")
            else:
                checks.append(f"{OK_MARK} {ctx.t(key)}")
        checks.extend(await self.tempvoice_checks(ctx))
        setup: list[str] = []
        if settings.log_channel_id is None:
            setup.append(f"{WARN_MARK} {ctx.t('diagnostic.logs_missing')}")
        else:
            lacking = await access.bot_missing(ctx.guild_id, Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES, settings.log_channel_id)
            mark = WARN_MARK if lacking else OK_MARK
            setup.append(f"{mark} {ctx.t('diagnostic.logs_blocked' if lacking else 'diagnostic.logs_ok', channel=f'<#{settings.log_channel_id}>')}")
        for entry in settings.thresholds:
            if await access.bot_missing(ctx.guild_id, KIND_PERMISSIONS[entry.action]):
                setup.append(f"{WARN_MARK} {ctx.t('diagnostic.threshold_blocked', rule=entry.render())}")
        roles = await access.guilds.roles(ctx.guild_id)
        bot_standing = await access.standing(ctx.guild_id, access.guilds.bot_id)
        bot_top = top_position(bot_standing.role_ids, roles, ctx.guild_id)
        above = [role["name"] for role in sorted(roles, key=lambda role: -role["position"]) if role["id"] != ctx.guild_id and role["position"] >= bot_top and role["id"] not in bot_standing.role_ids]
        if above:
            setup.append(f"{WARN_MARK} {ctx.t('diagnostic.roles_above', roles=', '.join(above[:15]))}")
        else:
            setup.append(f"{OK_MARK} {ctx.t('diagnostic.hierarchy_ok')}")
        intents = self.host.intents()
        if not intents & Intents.MESSAGE_CONTENT:
            setup.append(f"{WARN_MARK} {ctx.t('diagnostic.no_message_content')}")
        if not intents & Intents.GUILD_MEMBERS:
            setup.append(f"{WARN_MARK} {ctx.t('diagnostic.no_guild_members')}")
        if not intents & Intents.GUILD_VOICE_STATES:
            setup.append(f"{WARN_MARK} {ctx.t('diagnostic.no_voice_states')}")
        tickets = TicketStore(self.store)
        if tickets.categories(ctx.guild_id, enabled_only=True) and tickets.settings(ctx.guild_id).log_channel_id is None and settings.log_channel_id is None:
            setup.append(f"{WARN_MARK} {ctx.t('diagnostic.tickets_no_logs')}")
        pending = tickets.pending_transcripts(ctx.guild_id)
        if pending:
            setup.append(f"{WARN_MARK} {ctx.t('diagnostic.tickets_pending', count=pending)}")
        if settings.translation_provider != "none" and settings.translation_provider not in self.services.translation.available:
            setup.append(f"{WARN_MARK} {ctx.t('diagnostic.translation_gone', provider=settings.translation_provider)}")
        known = {channel.channel_id for channel in await access.guilds.channels(ctx.guild_id)}
        for key, channel_id in self.configured_channels(ctx.guild_id):
            if channel_id not in known:
                setup.append(f"{WARN_MARK} {ctx.t('diagnostic.channel_gone', module=ctx.t(key), channel=f'<#{channel_id}>')}")
        for checked in self.host.sections.checked():
            assert checked.problems is not None
            setup.extend(f"{WARN_MARK} {problem}" for problem in await checked.problems(ctx))
        tools = await self.tool_lines(ctx)
        problems = sum(1 for line in checks + setup + tools if line.startswith(WARN_MARK))
        summary = ctx.t("diagnostic.all_good") if problems == 0 else ctx.t("diagnostic.problems", count=problems)
        return card(
            self._title(ctx, "diagnostic"),
            color=category_color("config"),
            description=summary,
            fields=[*line_fields(ctx, ctx.t("diagnostic.permissions"), checks), *line_fields(ctx, ctx.t("diagnostic.setup"), setup), *line_fields(ctx, ctx.t("diagnostic.tools"), tools)],
        )

    async def tempvoice_checks(self, ctx: Context) -> list[str]:
        label = ctx.t("diagnostic.tempvoice")
        gaps = await tempvoice_gaps(self.services.access, TempVoiceStore(self.store), ctx.guild_id)
        if gaps is None:
            return [f"{IDLE_MARK} {label} : {ctx.t('diagnostic.tempvoice_idle')}"]
        if not gaps:
            return [f"{OK_MARK} {label}"]
        return [f"{WARN_MARK} {label} : {gap_text(ctx.t, gap)}" for gap in gaps]

    async def tool_lines(self, ctx: Context) -> list[str]:
        tools = await self.host.toolchain()
        found: list[str] = []
        if tools.ytdlp is None:
            found.append(f"{WARN_MARK} {ctx.t('diagnostic.ytdlp_missing')}")
        elif tools.web_music:
            found.append(f"{OK_MARK} {ctx.t('diagnostic.tool_version', name='yt-dlp', version=tools.ytdlp)}")
        else:
            found.append(f"{INFO_MARK} {ctx.t('diagnostic.ytdlp_off', version=tools.ytdlp)}")
        if tools.ffmpeg:
            found.append(f"{OK_MARK} {ctx.t('diagnostic.ffmpeg_ok', version=tools.ffmpeg_version or ctx.t('diagnostic.version_unknown'))}")
        else:
            found.append(f"{WARN_MARK} {ctx.t('diagnostic.ffmpeg_missing')}")
        found.append(f"{OK_MARK} {ctx.t('diagnostic.tool_version', name='Pillow', version=tools.pillow)}" if tools.pillow else f"{WARN_MARK} {ctx.t('diagnostic.pillow_missing')}")
        found.append(f"{OK_MARK} {ctx.t('diagnostic.tool_version', name='tzdata', version=tools.tzdata)}" if tools.tzdata else f"{WARN_MARK} {ctx.t('diagnostic.tzdata_missing')}")
        if tools.js == "active":
            found.append(f"{OK_MARK} {ctx.t('diagnostic.js_active', kind=tools.js_kind or '')}")
        elif tools.js == "disabled":
            found.append(f"{INFO_MARK} {ctx.t('diagnostic.js_disabled')}")
        elif tools.js == "missing":
            found.append(f"{INFO_MARK} {ctx.t('diagnostic.js_missing')}")
        else:
            found.append(f"{IDLE_MARK} {ctx.t('diagnostic.js_unused')}")
        external = self.host.external_ai
        if external is not None and self.host.registry.official:
            found.append(f"{INFO_MARK} {ctx.t('diagnostic.ai_external', host=external.host, model=external.model)}")
        return found

    async def diagnostic(self, ctx: Context, args: Args) -> None:
        await ctx.show(Panel([await self.diagnostic_embed(ctx)]))


def setup(host: Host) -> None:
    cog = ConfigCog(host)
    registry = host.registry
    guard = (MANAGE_GUILD,)
    registry.add(Command(("config", "voir"), cog.view, permissions=guard))
    registry.add(Command(("config", "logs"), cog.logs, (Param("salon", "channel"),), permissions=guard))
    registry.add(Command(("config", "langue"), cog.language, (Param("langue", "word", required=True, choices=("fr", "en")),), permissions=guard))
    registry.add(Command(("config", "traduction"), cog.translation, (Param("fournisseur", "word", required=True, choices=PROVIDERS),), permissions=guard))
    registry.add(Command(("config", "effacer-donnees"), cog.erase, permissions=guard, owner_only=True, cooldown=30.0))
    registry.add(Command(("config", "diagnostic"), cog.diagnostic, permissions=guard, cooldown=10.0))
    registry.add(Command(("config", "moderation", "paliers"), cog.thresholds, (Param("valeur", "text", required=True, max_length=THRESHOLDS_TEXT_MAX),), permissions=guard))
    registry.add(Command(("config", "moderation", "expiration"), cog.expiry, (Param("jours", "integer", required=True, min_value=0, max_value=EXPIRY_MAX),), permissions=guard))
    registry.add(Command(("config", "moderation", "mp"), cog.dm, (Param("actif", "boolean", required=True),), permissions=guard))
    registry.add(Command(("config", "moderation", "modele"), cog.template, (Param("texte", "text", required=True, max_length=TEMPLATE_MAX),), permissions=guard))
    registry.add(Command(("config", "moderation", "role-ajouter"), cog.role_add, (Param("role", "role", required=True),), permissions=guard))
    registry.add(Command(("config", "moderation", "role-retirer"), cog.role_remove, (Param("role", "role", required=True),), permissions=guard))
    registry.route("cfg:home", cog.go_home)
    registry.route("cfg:open", cog.open_section)
    registry.route("cfg:community", cog.open_section)
    registry.route("cfg:config", cog.open_section)
    registry.route("cfg:logs", cog.panel_logs)
    registry.route("cfg:logsoff", cog.panel_logs_off)
    registry.route("cfg:lang", cog.panel_language)
    registry.route("cfg:thr", cog.panel_thresholds_form, answer="modal")
    registry.route("cfg:thrsave", cog.panel_thresholds_save)
    registry.route("cfg:exp", cog.panel_expiry_form, answer="modal")
    registry.route("cfg:expsave", cog.panel_expiry_save)
    registry.route("cfg:dm", cog.panel_dm)
    registry.route("cfg:tpl", cog.panel_template_form, answer="modal")
    registry.route("cfg:tplsave", cog.panel_template_save)
    registry.route("cfg:tplreset", cog.panel_template_reset)
    registry.route("cfg:roles", cog.panel_roles)
    registry.route("cfg:tr", cog.panel_translation)
    registry.route("erase:step", cog.erase_open)
    registry.route("erase:step2", cog.erase_step)
    registry.route("erase:confirm", cog.erase_confirm)
    registry.route("erase:cancel", cog.erase_cancel)
