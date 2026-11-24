import {
  ActionRowBuilder,
  ButtonBuilder,
  EmbedBuilder,
  Intents,
  RcordBot,
  snowflakeTime,
} from "../src/index.ts";
import type { Interaction } from "../src/index.ts";

const token = process.env.RCORD_BOT_TOKEN ?? "";
const baseUrl = process.env.RCORD_URL ?? "http://127.0.0.1:8080";

if (token === "") {
  console.error("Définissez RCORD_BOT_TOKEN (Paramètres → Développeurs → votre application → Robot).");
  process.exit(1);
}

const bot = new RcordBot({ token, baseUrl, intents: Intents.GUILDS | Intents.GUILD_MESSAGES });

function pong(interaction: Interaction, round: number): { embeds: EmbedBuilder[]; components: ActionRowBuilder[] } {
  const latency = Math.max(0, Date.now() - snowflakeTime(interaction.id));
  const embed = new EmbedBuilder()
    .setTitle("Pong !")
    .setDescription(`Latence de l'aller-retour : ${latency} ms`)
    .setColor(0x5865f2)
    .addField("Demandé par", interaction.user.display_name ?? interaction.user.username, true)
    .addField("Essai", String(round), true)
    .setFooter("rcord-bot · starter TypeScript");
  const buttons = new ActionRowBuilder().addComponents(
    ButtonBuilder.primary(`ping:again:${round + 1}`, "Relancer"),
    ButtonBuilder.secondary("ping:thanks", "Merci"),
  );
  return { embeds: [embed], components: [buttons] };
}

bot.onReady(async (ready) => {
  const registered = await bot.registerCommands([
    { name: "ping", description: "Mesure la latence du robot" },
  ]);
  console.log(`prêt : ${ready.user.username}, ${registered.length} commande(s) enregistrée(s)`);
});

bot.onInteraction(async (interaction) => {
  if (interaction.isCommand && interaction.commandName === "ping") {
    await interaction.reply(pong(interaction, 1));
    return;
  }
  const customId = interaction.customId ?? "";
  if (customId.startsWith("ping:again:")) {
    const round = Number(customId.split(":")[2] ?? "1");
    await interaction.update(pong(interaction, Number.isFinite(round) ? round : 1));
    return;
  }
  if (customId === "ping:thanks") {
    await interaction.replyEphemeral(`Avec plaisir, ${interaction.user.username} !`);
  }
});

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
