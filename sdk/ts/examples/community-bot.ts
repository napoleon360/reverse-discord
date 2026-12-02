import { createReadStream, existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  ActionRowBuilder,
  BuilderError,
  ButtonBuilder,
  Colors,
  EmbedBuilder,
  ForbiddenError,
  Intents,
  InteractionExpiredError,
  ModalBuilder,
  NotFoundError,
  Permissions,
  RcordBot,
  SelectMenuBuilder,
  SlashCommandBuilder,
  TextInputBuilder,
  VoiceError,
  formatDuration,
  hasPermission,
  listen,
  oggOpusPackets,
  silence,
  sleep,
  snowflakeTime,
  timeoutSeconds,
} from "../src/index.ts";
import type { Channel, Cog, Interaction, Role, Snowflake, VoiceConnection } from "../src/index.ts";

const token = process.env.RCORD_BOT_TOKEN ?? "";
const baseUrl = process.env.RCORD_URL ?? "http://127.0.0.1:8080";
const melody = fileURLToPath(new URL("./assets/melody.opus", import.meta.url));

if (token === "") {
  console.error("Définissez RCORD_BOT_TOKEN (Paramètres → Développeurs → votre application → Robot).");
  process.exit(1);
}

const bot = new RcordBot({
  token,
  baseUrl,
  intents: Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.GUILD_VOICE_STATES,
  syncCommands: true,
  rest: {
    onRateLimit: (event) => console.warn(`[communauté] limite de débit sur ${event.method} ${event.path} : pause de ${Math.round(event.waitMs)} ms`),
  },
});

const NO_PERMISSION = "Vous n'avez pas la permission nécessaire pour cette commande.";

async function allowed(interaction: Interaction, permission: number, scope: "guild" | "channel" = "guild"): Promise<boolean> {
  const granted =
    scope === "channel"
      ? await bot.cache.memberChannelPermissions(interaction.channelId, interaction.user.id)
      : await bot.cache.memberPermissions(interaction.guildId, interaction.user.id);
  if (hasPermission(granted, permission)) {
    return true;
  }
  await interaction.replyEphemeral(NO_PERMISSION);
  return false;
}

async function channelNamed(guildId: Snowflake, name: string, kind: Channel["kind"]): Promise<Channel | undefined> {
  const channels = await bot.cache.guildChannels(guildId);
  return channels.find((channel) => channel.name === name && channel.kind === kind);
}

class UtilityCog implements Cog<RcordBot> {
  readonly name = "utility";

  readonly commands = [
    {
      data: new SlashCommandBuilder().setName("ping").setDescription("Mesure la latence du robot"),
      run: (interaction: Interaction) => interaction.reply(this.pong(interaction, 1)),
    },
    {
      data: new SlashCommandBuilder().setName("serveur").setDescription("Présente le serveur"),
      run: (interaction: Interaction) => this.server(interaction),
      cooldownMs: 5_000,
    },
  ];

  readonly buttons = [
    {
      prefix: "ping:again:",
      run: (interaction: Interaction) => {
        const round = Number(interaction.customIdParts[2] ?? "1");
        return interaction.update(this.pong(interaction, Number.isFinite(round) ? round : 1));
      },
    },
  ];

  pong(interaction: Interaction, round: number): { embeds: EmbedBuilder[]; components: ActionRowBuilder[] } {
    const latency = Math.max(0, Date.now() - snowflakeTime(interaction.id));
    const embed = new EmbedBuilder()
      .setTitle("Pong !")
      .setDescription(`Aller-retour : ${latency} ms · gateway : ${bot.latencyMs ?? "?"} ms`)
      .setColor(Colors.Blurple)
      .addFields({ name: "Demandé par", value: interaction.userName, inline: true }, { name: "Essai", value: String(round), inline: true })
      .setTimestamp();
    return { embeds: [embed], components: [new ActionRowBuilder(ButtonBuilder.primary(`ping:again:${round + 1}`, "Relancer"))] };
  }

  async server(interaction: Interaction): Promise<void> {
    await interaction.defer();
    const [guild, channels, roles] = await Promise.all([
      bot.cache.guild(interaction.guildId),
      bot.cache.guildChannels(interaction.guildId),
      bot.cache.guildRoles(interaction.guildId),
    ]);
    const embed = new EmbedBuilder()
      .setTitle(guild.name)
      .setColor(Colors.Green)
      .addFields(
        { name: "Salons", value: String(channels.length), inline: true },
        { name: "Rôles", value: String(roles.length), inline: true },
        { name: "Propriétaire", value: `<@${guild.owner_id}>`, inline: true },
      );
    await interaction.respond({ embeds: [embed] });
  }
}

class WelcomeCog implements Cog<RcordBot> {
  readonly name = "welcome";

  readonly events = [
    listen<RcordBot, "GUILD_MEMBER_ADD">("GUILD_MEMBER_ADD", async (member) => {
      if (member.user.bot === true) {
        return;
      }
      const channel = await channelNamed(member.guild_id, "bienvenue", "text");
      if (channel === undefined) {
        return;
      }
      const embed = new EmbedBuilder()
        .setTitle("Bienvenue !")
        .setDescription(`Bienvenue <@${member.user.id}> sur le serveur, présente-toi et choisis tes rôles avec /roles.`)
        .setColor(Colors.Fuchsia);
      await bot.sendMessage(channel.id, { embeds: [embed] });
    }),
  ];
}

async function topPosition(guildId: Snowflake, userId: Snowflake): Promise<number> {
  const [roles, member] = await Promise.all([bot.cache.guildRoles(guildId), bot.cache.member(guildId, userId)]);
  return Math.max(0, ...roles.filter((role) => member.role_ids.includes(role.id)).map((role) => role.position));
}

async function targetProblem(interaction: Interaction, targetId: Snowflake): Promise<string | null> {
  const guild = await bot.cache.guild(interaction.guildId);
  if (targetId === interaction.user.id) {
    return "Vous ne pouvez pas vous modérer vous-même.";
  }
  if (targetId === bot.user?.id) {
    return "Le robot ne peut pas se modérer lui-même.";
  }
  if (targetId === guild.owner_id) {
    return "Le propriétaire du serveur ne peut pas être modéré.";
  }
  try {
    await bot.cache.member(interaction.guildId, targetId);
  } catch (error) {
    if (error instanceof NotFoundError) {
      return `<@${targetId}> n'est pas membre de ce serveur.`;
    }
    throw error;
  }
  const target = await topPosition(interaction.guildId, targetId);
  if (interaction.user.id !== guild.owner_id && target >= (await topPosition(interaction.guildId, interaction.user.id))) {
    return `Vous ne pouvez pas modérer <@${targetId}> : son rôle le plus haut est égal ou supérieur au vôtre.`;
  }
  if (hasPermission(await bot.cache.memberPermissions(interaction.guildId, targetId), Permissions.ADMINISTRATOR)) {
    return `<@${targetId}> est administrateur du serveur : il ne peut pas être modéré.`;
  }
  if (target >= (await topPosition(interaction.guildId, bot.user?.id ?? ""))) {
    return `<@${targetId}> est hors de portée du robot : son rôle est au-dessus de celui du robot.`;
  }
  return null;
}

function auditReason(interaction: Interaction, fallback: string): string {
  const given = interaction.getString("raison")?.trim() ?? "";
  return `${given === "" ? fallback : given} (par ${interaction.userName})`;
}

async function refusedAction(interaction: Interaction, targetId: Snowflake, error: unknown): Promise<boolean> {
  if (error instanceof ForbiddenError) {
    await interaction.replyEphemeral(`<@${targetId}> est hors de portée du robot : son rôle est au-dessus de celui du robot.`);
    return true;
  }
  if (error instanceof NotFoundError) {
    await interaction.replyEphemeral(`<@${targetId}> n'est pas membre de ce serveur.`);
    return true;
  }
  return false;
}

class ModerationCog implements Cog<RcordBot> {
  readonly name = "moderation";
  #warnings = new Map<string, number>();

  readonly commands = [
    {
      data: new SlashCommandBuilder()
        .setName("mod")
        .setDescription("Outils de modération")
        .addSubcommand((sub) =>
          sub
            .setName("avertir")
            .setDescription("Avertit un membre")
            .addUserOption((option) => option.setName("membre").setDescription("Membre visé").setRequired())
            .addStringOption((option) => option.setName("raison").setDescription("Raison").setRequired().setMaxLength(200)),
        )
        .addSubcommand((sub) =>
          sub
            .setName("exclure")
            .setDescription("Exclut temporairement un membre")
            .addUserOption((option) => option.setName("membre").setDescription("Membre visé").setRequired())
            .addStringOption((option) => option.setName("duree").setDescription("10s, 5m, 2h ou 7d (28 jours au plus)").setRequired().setMaxLength(20))
            .addStringOption((option) => option.setName("raison").setDescription("Raison").setMaxLength(200)),
        )
        .addSubcommand((sub) =>
          sub
            .setName("expulser")
            .setDescription("Expulse un membre")
            .addUserOption((option) => option.setName("membre").setDescription("Membre visé").setRequired())
            .addStringOption((option) => option.setName("raison").setDescription("Raison").setMaxLength(200)),
        )
        .addSubcommand((sub) =>
          sub
            .setName("purge")
            .setDescription("Supprime les derniers messages du salon")
            .addIntegerOption((option) => option.setName("nombre").setDescription("De 2 à 100").setRequired().setMinValue(2).setMaxValue(100))
            .addStringOption((option) => option.setName("raison").setDescription("Raison").setMaxLength(200)),
        ),
      subcommands: {
        avertir: (interaction: Interaction) => this.warn(interaction),
        exclure: (interaction: Interaction) => this.timeout(interaction),
        expulser: (interaction: Interaction) => this.kick(interaction),
        purge: (interaction: Interaction) => this.purge(interaction),
      },
      autoDefer: { ephemeral: true },
    },
  ];

  async warn(interaction: Interaction): Promise<void> {
    const target = interaction.getUserId("membre") ?? "";
    if (!(await allowed(interaction, Permissions.MODERATE_MEMBERS))) {
      return;
    }
    const problem = await targetProblem(interaction, target);
    if (problem !== null) {
      await interaction.replyEphemeral(problem);
      return;
    }
    const key = `${interaction.guildId}:${target}`;
    const count = (this.#warnings.get(key) ?? 0) + 1;
    this.#warnings.set(key, count);
    const embed = new EmbedBuilder()
      .setTitle("Avertissement")
      .setDescription(`<@${target}> a reçu un avertissement.`)
      .addFields({ name: "Raison", value: interaction.requireString("raison") }, { name: "Total", value: String(count), inline: true })
      .setColor(Colors.Yellow)
      .setFooter(`Par ${interaction.userName}`);
    await interaction.reply({ embeds: [embed] });
  }

  async timeout(interaction: Interaction): Promise<void> {
    const target = interaction.getUserId("membre") ?? "";
    const typed = interaction.getString("duree") ?? "";
    if (!(await allowed(interaction, Permissions.MODERATE_MEMBERS))) {
      return;
    }
    let seconds: number;
    try {
      seconds = timeoutSeconds(typed);
    } catch (error) {
      if (error instanceof BuilderError) {
        await interaction.replyEphemeral(`Durée invalide : « ${typed} ». Utilisez par exemple 10s, 5m, 2h ou 7d, entre 10 secondes et 28 jours.`);
        return;
      }
      throw error;
    }
    const problem = await targetProblem(interaction, target);
    if (problem !== null) {
      await interaction.replyEphemeral(problem);
      return;
    }
    try {
      await bot.timeout(interaction.guildId, target, seconds, { reason: auditReason(interaction, "Exclusion") });
    } catch (error) {
      if (await refusedAction(interaction, target, error)) {
        return;
      }
      throw error;
    }
    await interaction.reply(`<@${target}> est exclu pour ${formatDuration(seconds)}.`);
  }

  async kick(interaction: Interaction): Promise<void> {
    const target = interaction.getUserId("membre") ?? "";
    if (!(await allowed(interaction, Permissions.KICK_MEMBERS))) {
      return;
    }
    const problem = await targetProblem(interaction, target);
    if (problem !== null) {
      await interaction.replyEphemeral(problem);
      return;
    }
    try {
      await bot.kick(interaction.guildId, target, { reason: auditReason(interaction, "Expulsion") });
    } catch (error) {
      if (await refusedAction(interaction, target, error)) {
        return;
      }
      throw error;
    }
    await interaction.reply(`<@${target}> a été expulsé.`);
  }

  async purge(interaction: Interaction): Promise<void> {
    if (!(await allowed(interaction, Permissions.MANAGE_MESSAGES, "channel"))) {
      return;
    }
    const history = await bot.api.messages(interaction.channelId, { limit: interaction.getInteger("nombre") ?? 2 });
    if (history.length < 2) {
      await interaction.replyEphemeral("Il faut au moins deux messages à supprimer.");
      return;
    }
    const removed = await bot.bulkDelete(interaction.channelId, history, { reason: auditReason(interaction, "Purge") });
    await interaction.replyEphemeral(`${removed.ids.length} message(s) supprimé(s).`);
  }
}

class TicketsCog implements Cog<RcordBot> {
  readonly name = "tickets";

  readonly commands = [
    {
      data: new SlashCommandBuilder()
        .setName("ticket")
        .setDescription("Tickets et candidatures")
        .addSubcommand((sub) => sub.setName("panneau").setDescription("Publie le panneau des tickets")),
      subcommands: { panneau: (interaction: Interaction) => this.panel(interaction) },
    },
  ];

  readonly buttons = [
    { prefix: "ticket:open", run: (interaction: Interaction) => this.form(interaction) },
    { prefix: "ticket:apply", run: (interaction: Interaction) => this.application(interaction) },
    { prefix: "ticket:close:", run: (interaction: Interaction) => this.close(interaction) },
  ];

  readonly modals = [
    { prefix: "ticket:form", run: (interaction: Interaction) => this.open(interaction) },
    { prefix: "ticket:application", run: (interaction: Interaction) => this.apply(interaction) },
  ];

  async panel(interaction: Interaction): Promise<void> {
    if (!(await allowed(interaction, Permissions.MANAGE_CHANNELS))) {
      return;
    }
    await interaction.defer();
    const embed = new EmbedBuilder()
      .setTitle("Besoin d'aide ?")
      .setDescription("Ouvrez un ticket privé avec l'équipe, ou déposez votre candidature.")
      .setColor(Colors.Blurple)
      .setFooter("Support du serveur");
    const row = new ActionRowBuilder(
      ButtonBuilder.primary("ticket:open", "Ouvrir un ticket").setEmoji("🎫"),
      ButtonBuilder.secondary("ticket:apply", "Postuler"),
    );
    await interaction.respond({ embeds: [embed], components: [row] });
  }

  form(interaction: Interaction): Promise<unknown> {
    return interaction.showModal(
      new ModalBuilder("ticket:form", "Nouveau ticket").addInputs(
        TextInputBuilder.short("subject", "Sujet").setLength(3, 60).setPlaceholder("Remboursement, signalement…"),
        TextInputBuilder.paragraph("details", "Détails").setRequired(false).setMaxLength(1_000),
      ),
    );
  }

  application(interaction: Interaction): Promise<unknown> {
    return interaction.showModal(
      new ModalBuilder("ticket:application", "Candidature").addInputs(
        TextInputBuilder.short("pseudo", "Pseudo").setLength(2, 32),
        TextInputBuilder.short("age", "Âge").setLength(1, 3),
        TextInputBuilder.paragraph("motivation", "Motivation").setLength(20, 1_000),
      ),
    );
  }

  async #category(guildId: Snowflake): Promise<Channel> {
    return (await channelNamed(guildId, "Tickets", "category")) ?? bot.api.createChannel(guildId, { name: "Tickets", kind: "category" });
  }

  async open(interaction: Interaction): Promise<void> {
    await interaction.defer({ ephemeral: true });
    const category = await this.#category(interaction.guildId);
    const subject = interaction.requireField("subject");
    const name = `ticket-${interaction.user.username.replace(/[^a-z0-9]/gi, "").toLowerCase().slice(0, 20) || interaction.user.id}`;
    const channel = await bot.api.createChannel(interaction.guildId, { name, kind: "text", parent_id: category.id });
    const access = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES;
    await bot.api.setOverwrite(channel.id, bot.user?.id ?? "", { target_kind: "member", allow: access });
    await bot.api.setOverwrite(channel.id, interaction.user.id, { target_kind: "member", allow: access });
    await bot.api.setOverwrite(channel.id, interaction.guildId, { target_kind: "role", deny: Permissions.VIEW_CHANNEL });
    const embed = new EmbedBuilder()
      .setTitle(`Ticket : ${subject}`)
      .setDescription(interaction.field("details") || "Aucun détail fourni.")
      .setAuthor(interaction.userName)
      .setColor(Colors.Blurple)
      .setTimestamp();
    await bot.sendMessage(channel.id, {
      content: `<@${interaction.user.id}>, l'équipe arrive.`,
      embeds: [embed],
      components: [new ActionRowBuilder(ButtonBuilder.danger(`ticket:close:${channel.id}`, "Fermer le ticket"))],
    });
    await interaction.editReply(`Ticket ouvert : <#${channel.id}>`);
  }

  async apply(interaction: Interaction): Promise<void> {
    await interaction.defer({ ephemeral: true });
    const staff = await channelNamed(interaction.guildId, "candidatures", "text");
    const embed = new EmbedBuilder()
      .setTitle(`Candidature de ${interaction.requireField("pseudo")}`)
      .addFields({ name: "Âge", value: interaction.requireField("age"), inline: true }, { name: "Motivation", value: interaction.requireField("motivation") })
      .setColor(Colors.Green)
      .setTimestamp();
    if (staff !== undefined) {
      await bot.sendMessage(staff.id, { embeds: [embed] });
    }
    await interaction.respond({ content: "Candidature envoyée, merci !", embeds: [embed] });
  }

  async close(interaction: Interaction): Promise<void> {
    const channelId = interaction.customIdParts[2] ?? interaction.channelId;
    await interaction.replyEphemeral("Fermeture du ticket…");
    await bot.api.deleteChannel(channelId);
  }
}

class RolesCog implements Cog<RcordBot> {
  readonly name = "roles";

  readonly commands = [
    {
      data: new SlashCommandBuilder().setName("roles").setDescription("Choisir ses rôles"),
      run: (interaction: Interaction) => this.menu(interaction),
    },
  ];

  readonly selects = [{ prefix: "roles:pick", run: (interaction: Interaction) => this.pick(interaction) }];

  async #assignable(guildId: Snowflake): Promise<Role[]> {
    const self = bot.user?.id ?? "";
    const [roles, member] = await Promise.all([bot.cache.guildRoles(guildId), bot.cache.member(guildId, self)]);
    const top = Math.max(0, ...roles.filter((role) => member.role_ids.includes(role.id)).map((role) => role.position));
    return roles.filter((role) => role.id !== guildId && !member.role_ids.includes(role.id) && role.position < top && role.permissions === 0).slice(0, 25);
  }

  async menu(interaction: Interaction): Promise<void> {
    await interaction.defer({ ephemeral: true });
    const roles = await this.#assignable(interaction.guildId);
    if (roles.length === 0) {
      await interaction.respond("Aucun rôle n'est proposé sur ce serveur.");
      return;
    }
    const menu = new SelectMenuBuilder("roles:pick")
      .setPlaceholder("Vos rôles")
      .addOptions(...roles.map((role) => ({ label: role.name, value: role.id })))
      .setRange(0, roles.length);
    await interaction.respond({ content: "Choisissez vos rôles :", components: [new ActionRowBuilder(menu)] });
  }

  async pick(interaction: Interaction): Promise<void> {
    await interaction.deferUpdate();
    const offered = await this.#assignable(interaction.guildId);
    const member = await bot.cache.member(interaction.guildId, interaction.user.id);
    const chosen = new Set(interaction.values);
    for (const role of offered) {
      const has = member.role_ids.includes(role.id);
      if (chosen.has(role.id) && !has) {
        await bot.api.addRole(interaction.guildId, interaction.user.id, role.id);
      } else if (!chosen.has(role.id) && has) {
        await bot.api.removeRole(interaction.guildId, interaction.user.id, role.id);
      }
    }
    await interaction.followUp(`Rôles mis à jour : ${[...chosen].map((id) => `<@&${id}>`).join(", ") || "aucun"}.`, { ephemeral: true });
  }
}

type Opener = (signal: AbortSignal, read: number) => AsyncIterable<Uint8Array> | Iterable<Uint8Array>;

async function* skipping(packets: AsyncIterable<Uint8Array>, count: number): AsyncGenerator<Uint8Array> {
  let index = 0;
  for await (const packet of packets) {
    index += 1;
    if (index > count) {
      yield packet;
    }
  }
}

function httpStation(url: string): Opener {
  return (signal, read) =>
    (async function* stream(): AsyncGenerator<Uint8Array> {
      const response = await fetch(url, { signal });
      if (!response.ok || response.body === null) {
        throw new Error(`HTTP ${response.status}`);
      }
      const onDemand = response.headers.get("content-length") !== null;
      yield* skipping(oggOpusPackets(response.body), onDemand ? read : 0);
    })();
}

function stations(): Map<string, Opener> {
  const known = new Map<string, Opener>([
    ["melodie", (_signal, read) => (existsSync(melody) ? skipping(oggOpusPackets(createReadStream(melody)), read) : silence(100))],
    ["silence", () => silence(100)],
  ]);
  for (const entry of (process.env.RCORD_RADIO_STATIONS ?? "").split(";")) {
    const [name, url] = entry.split("=", 2).map((part) => part.trim());
    if (name !== undefined && name !== "" && url !== undefined && /^https?:\/\//.test(url)) {
      known.set(name, httpStation(url));
    }
  }
  return known;
}

const STATIONS = stations();
const STATION_LABELS: Readonly<Record<string, string>> = { melodie: "Mélodie (fichier Ogg Opus)", silence: "Silence (2 secondes)" };

function stationLabel(name: string): string {
  return STATION_LABELS[name] ?? `${name} (flux HTTP)`;
}
const STREAM_RETRIES = 3;

const VOICE_REFUSALS: Readonly<Record<number, string>> = {
  40087: "il lui faut voir le salon, s'y connecter et y parler",
  40088: "trop de robots sont déjà en vocal",
  40032: "le salon est plein",
};

type Playing = { channelId: Snowflake; station: string; controller: AbortController };

async function* guarded(source: AsyncIterable<Uint8Array> | Iterable<Uint8Array>, state: { read: number; error: unknown }): AsyncGenerator<Uint8Array> {
  try {
    for await (const packet of source) {
      state.read += 1;
      yield packet;
    }
  } catch (error) {
    state.error = error;
  }
}

async function announce(interaction: Interaction, text: string): Promise<void> {
  try {
    await interaction.followUp(text);
  } catch (error) {
    if (!(error instanceof InteractionExpiredError)) {
      throw error;
    }
    await bot.sendMessage(interaction.channelId, text);
  }
}

class MusicCog implements Cog<RcordBot> {
  readonly name = "music";
  #playing = new Map<Snowflake, Playing>();

  readonly commands = [
    {
      data: new SlashCommandBuilder()
        .setName("radio")
        .setDescription("Radio du serveur")
        .addSubcommand((sub) =>
          sub
            .setName("jouer")
            .setDescription("Joue une station dans un salon vocal")
            .addStringOption((option) => option.setName("station").setDescription("Station").setAutocomplete())
            .addChannelOption((option) => option.setName("salon").setDescription("Salon vocal (par défaut, le vôtre)")),
        )
        .addSubcommand((sub) => sub.setName("stop").setDescription("Arrête la lecture en cours"))
        .addSubcommand((sub) => sub.setName("quitter").setDescription("Quitte le salon vocal")),
      subcommands: {
        jouer: (interaction: Interaction) => this.play(interaction),
        stop: (interaction: Interaction) => this.stop(interaction),
        quitter: (interaction: Interaction) => this.leave(interaction),
      },
      autocomplete: (interaction: Interaction) => {
        const typed = (interaction.focused?.value ?? "").toLowerCase();
        return interaction.autocomplete(
          [...STATIONS.keys()].filter((name) => name.includes(typed) || stationLabel(name).toLowerCase().includes(typed)).map((name) => ({ name: stationLabel(name), value: name })),
        );
      },
    },
  ];

  async play(interaction: Interaction): Promise<void> {
    const station = interaction.getString("station") ?? "melodie";
    const open = STATIONS.get(station);
    if (open === undefined) {
      await interaction.replyEphemeral(`Station introuvable : « ${station} ». Stations disponibles : ${[...STATIONS.keys()].join(", ")}.`);
      return;
    }
    const channelId = interaction.getChannelId("salon") ?? bot.cache.voiceChannelOf(interaction.guildId, interaction.user.id);
    if (channelId === null) {
      await interaction.replyEphemeral("Rejoignez un salon vocal ou indiquez-en un avec l'option salon.");
      return;
    }
    const channel = await bot.cache.channel(channelId).catch(() => null);
    if (channel === null || channel.guild_id !== interaction.guildId || channel.kind !== "voice") {
      await interaction.replyEphemeral(`<#${channelId}> n'est pas un salon vocal.`);
      return;
    }
    const busy = this.#playing.get(interaction.guildId);
    if (busy !== undefined) {
      await interaction.replyEphemeral(`La radio joue déjà « ${busy.station} » dans <#${busy.channelId}>. Utilisez /radio stop pour l'arrêter.`);
      return;
    }
    const playing: Playing = { channelId, station, controller: new AbortController() };
    this.#playing.set(interaction.guildId, playing);
    try {
      await interaction.defer();
      let connection: VoiceConnection;
      try {
        connection = await bot.joinVoice(interaction.guildId, channelId);
      } catch (error) {
        const reason = error instanceof VoiceError && error.code !== null ? (VOICE_REFUSALS[error.code] ?? "connexion refusée") : "connexion refusée";
        await interaction.editReply(`Le robot ne peut pas rejoindre <#${channelId}> : ${reason}.`);
        return;
      }
      await interaction.editReply(`Lecture de « ${station} » dans <#${channelId}>.`);
      const outcome = await this.#stream(connection, playing, open);
      this.#release(interaction.guildId, playing);
      await announce(interaction, outcome);
    } finally {
      this.#release(interaction.guildId, playing);
    }
  }

  #release(guildId: Snowflake, playing: Playing): void {
    if (this.#playing.get(guildId) === playing) {
      this.#playing.delete(guildId);
    }
  }

  async #stream(connection: VoiceConnection, playing: Playing, open: Opener): Promise<string> {
    const { signal } = playing.controller;
    let frames = 0;
    let read = 0;
    let cuts = 0;
    let failures = 0;
    for (;;) {
      if (signal.aborted) {
        return `Lecture arrêtée : « ${playing.station} » après ${frames} trame(s).`;
      }
      const state: { read: number; error: unknown } = { read: 0, error: null };
      let source: AsyncIterable<Uint8Array> | Iterable<Uint8Array>;
      try {
        source = guarded(open(signal, read), state);
      } catch (error) {
        state.error = error;
        source = [];
      }
      const result = await connection.play(source, { signal });
      frames += result.sent;
      read += state.read;
      if (signal.aborted) {
        return `Lecture arrêtée : « ${playing.station} » après ${frames} trame(s).`;
      }
      if (result.aborted) {
        return `Lecture interrompue : le robot a quitté <#${playing.channelId}>.`;
      }
      if (state.error === null) {
        return `Lecture terminée : « ${playing.station} », ${frames} trame(s)${cuts > 0 ? `, ${cuts} coupure(s) du flux rattrapée(s)` : ""}.`;
      }
      failures = state.read > 0 ? 1 : failures + 1;
      if (failures > STREAM_RETRIES) {
        return `Flux coupé : « ${playing.station} » ne répond plus après ${frames} trame(s).`;
      }
      if (state.read > 0) {
        cuts += 1;
      }
      await sleep(500 * 2 ** (failures - 1), signal).catch(() => undefined);
    }
  }

  async stop(interaction: Interaction): Promise<void> {
    const playing = this.#playing.get(interaction.guildId);
    if (playing === undefined) {
      await interaction.replyEphemeral("Aucune lecture en cours sur ce serveur.");
      return;
    }
    playing.controller.abort();
    await interaction.replyEphemeral("Lecture arrêtée.");
  }

  async leave(interaction: Interaction): Promise<void> {
    this.#playing.get(interaction.guildId)?.controller.abort();
    const left = bot.voiceConnection(interaction.guildId) !== null && bot.leaveVoice(interaction.guildId);
    await interaction.replyEphemeral(left ? "Le robot quitte le salon vocal." : "Le robot n'est pas en vocal.");
  }
}

bot.commands.onError(async (error, interaction) => {
  const age = Date.now() - snowflakeTime(interaction.id);
  console.error(`[communauté] /${interaction.commandName ?? interaction.customId} (${age} ms après l'interaction) : ${String(error)}`);
});

for (const cog of [new UtilityCog(), new WelcomeCog(), new ModerationCog(), new TicketsCog(), new RolesCog(), new MusicCog()]) {
  await bot.addCog(cog);
}

bot.onFatal((error) => {
  console.error(`arrêt : ${error.message}`);
  process.exit(2);
});

for (const signal of ["SIGINT", "SIGTERM"] as const) {
  process.on(signal, () => {
    bot.stop();
    process.exit(0);
  });
}

await bot.start();
console.log(`prêt : ${bot.user?.username ?? "?"}, cogs ${bot.cogs.join(", ")}, commandes ${bot.commands.commandNames.join(", ")}`);
