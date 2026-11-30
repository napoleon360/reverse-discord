import { createReadStream, existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  ActionRowBuilder,
  ButtonBuilder,
  Colors,
  EmbedBuilder,
  Intents,
  ModalBuilder,
  Permissions,
  RcordApiError,
  RcordBot,
  SelectMenuBuilder,
  SlashCommandBuilder,
  TextInputBuilder,
  hasPermission,
  isTimeoutDuration,
  listen,
  oggOpusPackets,
  silence,
  snowflakeTime,
} from "../src/index.ts";
import type { Channel, Cog, Interaction, Role, Snowflake } from "../src/index.ts";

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

async function allowed(interaction: Interaction, permission: number): Promise<boolean> {
  const granted = await bot.cache.memberPermissions(interaction.guildId, interaction.user.id);
  if (hasPermission(granted, permission)) {
    return true;
  }
  await interaction.respond("Vous n'avez pas la permission nécessaire pour cette commande.", { ephemeral: true });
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
            .addIntegerOption((option) =>
              option
                .setName("duree")
                .setDescription("Durée")
                .setRequired()
                .addChoices({ name: "1 minute", value: 60 }, { name: "10 minutes", value: 600 }, { name: "1 heure", value: 3_600 }, { name: "1 jour", value: 86_400 }),
            ),
        )
        .addSubcommand((sub) =>
          sub
            .setName("expulser")
            .setDescription("Expulse un membre")
            .addUserOption((option) => option.setName("membre").setDescription("Membre visé").setRequired())
            .addStringOption((option) => option.setName("raison").setDescription("Raison")),
        )
        .addSubcommand((sub) =>
          sub
            .setName("purge")
            .setDescription("Supprime les derniers messages du salon")
            .addIntegerOption((option) => option.setName("nombre").setDescription("De 2 à 100").setRequired().setMinValue(2).setMaxValue(100)),
        ),
      subcommands: {
        avertir: (interaction: Interaction) => this.warn(interaction),
        exclure: (interaction: Interaction) => this.timeout(interaction),
        expulser: (interaction: Interaction) => this.kick(interaction),
        purge: (interaction: Interaction) => this.purge(interaction),
      },
    },
  ];

  async warn(interaction: Interaction): Promise<void> {
    await interaction.defer();
    if (!(await allowed(interaction, Permissions.MODERATE_MEMBERS))) {
      return;
    }
    const target = interaction.getUserId("membre") ?? "";
    const key = `${interaction.guildId}:${target}`;
    const count = (this.#warnings.get(key) ?? 0) + 1;
    this.#warnings.set(key, count);
    const embed = new EmbedBuilder()
      .setTitle("Avertissement")
      .setDescription(`<@${target}> a reçu un avertissement.`)
      .addFields({ name: "Raison", value: interaction.requireString("raison") }, { name: "Total", value: String(count), inline: true })
      .setColor(Colors.Yellow)
      .setFooter(`Par ${interaction.userName}`);
    await interaction.respond({ embeds: [embed] });
  }

  async timeout(interaction: Interaction): Promise<void> {
    await interaction.defer();
    if (!(await allowed(interaction, Permissions.MODERATE_MEMBERS))) {
      return;
    }
    const target = interaction.getUserId("membre") ?? "";
    const chosen = interaction.getInteger("duree") ?? 60;
    const seconds = isTimeoutDuration(chosen) ? chosen : 60;
    await bot.api.timeout(interaction.guildId, target, seconds, `Exclusion par ${interaction.userName}`);
    await interaction.respond(`<@${target}> est exclu pour ${seconds / 60} min.`);
  }

  async kick(interaction: Interaction): Promise<void> {
    await interaction.defer();
    if (!(await allowed(interaction, Permissions.KICK_MEMBERS))) {
      return;
    }
    const target = interaction.getUserId("membre") ?? "";
    try {
      await bot.api.kick(interaction.guildId, target, interaction.getString("raison") ?? undefined);
      await interaction.respond(`<@${target}> a été expulsé.`);
    } catch (error) {
      if (error instanceof RcordApiError && (error.isForbidden || error.isNotFound)) {
        await interaction.respond("Ce membre est hors de portée du robot (hiérarchie des rôles).");
        return;
      }
      throw error;
    }
  }

  async purge(interaction: Interaction): Promise<void> {
    await interaction.defer({ ephemeral: true });
    if (!(await allowed(interaction, Permissions.MANAGE_MESSAGES))) {
      return;
    }
    const history = await bot.api.messages(interaction.channelId, { limit: interaction.getInteger("nombre") ?? 2 });
    const removed = history.length >= 2 ? await bot.api.bulkDelete(interaction.channelId, history.map((message) => message.id)) : { ids: [] };
    await interaction.editReply(`${removed.ids.length} message(s) supprimé(s).`);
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
    await interaction.defer();
    if (!(await allowed(interaction, Permissions.MANAGE_CHANNELS))) {
      return;
    }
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

const TRACKS = [
  { name: "Mélodie (fichier Ogg Opus)", value: "melodie" },
  { name: "Silence (2 secondes)", value: "silence" },
];

class MusicCog implements Cog<RcordBot> {
  readonly name = "music";

  readonly commands = [
    {
      data: new SlashCommandBuilder()
        .setName("radio")
        .setDescription("Radio du serveur")
        .addSubcommand((sub) =>
          sub
            .setName("jouer")
            .setDescription("Joue une piste dans un salon vocal")
            .addChannelOption((option) => option.setName("salon").setDescription("Salon vocal").setRequired())
            .addStringOption((option) => option.setName("piste").setDescription("Piste").setAutocomplete()),
        )
        .addSubcommand((sub) => sub.setName("stop").setDescription("Arrête la piste en cours"))
        .addSubcommand((sub) => sub.setName("quitter").setDescription("Quitte le salon vocal")),
      subcommands: {
        jouer: (interaction: Interaction) => this.play(interaction),
        stop: (interaction: Interaction) => this.stop(interaction),
        quitter: (interaction: Interaction) => this.leave(interaction),
      },
      autocomplete: (interaction: Interaction) => {
        const typed = (interaction.focused?.value ?? "").toLowerCase();
        return interaction.autocomplete(TRACKS.filter((track) => track.name.toLowerCase().includes(typed) || track.value.includes(typed)));
      },
    },
  ];

  async play(interaction: Interaction): Promise<void> {
    const channelId = interaction.getChannelId("salon") ?? "";
    const track = interaction.getString("piste") ?? "melodie";
    await interaction.reply(`Lecture de « ${track} » dans <#${channelId}>.`);
    const connection = await bot.joinVoice(interaction.guildId, channelId);
    const source = track === "silence" || !existsSync(melody) ? silence(100) : oggOpusPackets(createReadStream(melody));
    const result = await connection.play(source);
    await interaction.followUp(`Piste terminée : ${result.sent} trame(s) envoyée(s), ${connection.listenerCount} auditeur(s).`);
  }

  async stop(interaction: Interaction): Promise<void> {
    bot.voiceConnection(interaction.guildId)?.stop();
    await interaction.replyEphemeral("Lecture arrêtée.");
  }

  async leave(interaction: Interaction): Promise<void> {
    const left = bot.leaveVoice(interaction.guildId);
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
