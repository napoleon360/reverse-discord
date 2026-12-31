export type DocLanguage = "ts" | "python";

export type DocRoute = { method: string; path: string; who: string; summary: string };

export type DocRow = { name: string; detail: string };

export const QUICKSTART_STEPS: readonly string[] = [
  "Onglet « Applications et robots » : créez une application, puis copiez le jeton du robot (il n'est montré qu'une fois).",
  "Onglet « Installation » de l'application : cochez « Voir les salons » et « Envoyer des messages », puis ouvrez le lien d'invitation et choisissez votre serveur.",
  "Installez le SDK officiel depuis le dépôt rcord (dossier sdk/ts ou sdk/python), sans aucune autre dépendance.",
  "Copiez le code ci-dessous dans un fichier : l'adresse de cette instance y est déjà renseignée.",
  "Lancez-le avec votre jeton, puis tapez /ping dans un salon où se trouve le robot.",
];

export function instanceOrigin(raw: string): string {
  return raw.trim().replace(/\/+$/, "").replace(/\/api\/v1$/, "");
}

export function installCommand(language: DocLanguage): string {
  return language === "ts"
    ? "cd chemin/vers/rcord/sdk/ts && npm install && npm run build\ncd mon-robot && npm install chemin/vers/rcord/sdk/ts\n# Node 22.18 ou plus lance bot.ts tel quel ; fetch et WebSocket natifs, aucune dépendance"
    : "pip install chemin/vers/rcord/sdk/python\n# Python 3.11 ou plus, bibliothèque standard uniquement";
}

export type DocShell = "bash" | "powershell";

export const DOC_SHELLS: ReadonlyArray<{ id: DocShell; language: string; hint: string }> = [
  { id: "bash", language: "bash", hint: "Linux, macOS ou Git Bash" },
  { id: "powershell", language: "PowerShell", hint: "Windows, PowerShell 5.1 ou 7" },
];

export const TOKEN_PLACEHOLDER = "votre-jeton";

export function runCommand(language: DocLanguage, origin: string, shell: DocShell): string {
  const url = instanceOrigin(origin);
  const program = language === "ts" ? "node bot.ts" : "python bot.py";
  return shell === "bash"
    ? `RCORD_URL="${url}" RCORD_BOT_TOKEN="${TOKEN_PLACEHOLDER}" ${program}`
    : `$env:RCORD_URL = "${url}"; $env:RCORD_BOT_TOKEN = "${TOKEN_PLACEHOLDER}"; ${program}`;
}

export function quickstart(language: DocLanguage, origin: string): string {
  const url = instanceOrigin(origin);
  if (language === "ts") {
    return `import { ActionRowBuilder, ButtonBuilder, EmbedBuilder, Intents, RcordBot } from "rcord-bot";

const bot = new RcordBot({
  token: process.env.RCORD_BOT_TOKEN ?? "",
  baseUrl: process.env.RCORD_URL ?? "${url}",
  intents: Intents.GUILDS | Intents.GUILD_MESSAGES,
});

bot.onReady(async () => {
  await bot.registerCommands([{ name: "ping", description: "Mesure la latence du robot" }]);
  console.log("prêt : tapez /ping");
});

bot.onInteraction(async (interaction) => {
  if (interaction.commandName === "ping") {
    const embed = new EmbedBuilder().setTitle("Pong !").setDescription("Le robot répond.").setColor(0x5865f2);
    const row = new ActionRowBuilder().addComponents(ButtonBuilder.primary("ping:again", "Relancer"));
    await interaction.reply({ embeds: [embed], components: [row] });
  } else if (interaction.customId === "ping:again") {
    await interaction.replyEphemeral(\`Encore là, \${interaction.user.username} !\`);
  }
});

await bot.start();
`;
  }
  return `import os

from rcord_bot import ActionRow, Button, Embed, Intents, RcordBot

bot = RcordBot(
    os.environ["RCORD_BOT_TOKEN"],
    os.environ.get("RCORD_URL", "${url}"),
    intents=Intents.GUILDS | Intents.GUILD_MESSAGES,
)


@bot.on_ready
async def ready(payload):
    await bot.register_commands([{"name": "ping", "description": "Mesure la latence du robot"}])
    print("prêt : tapez /ping")


@bot.on_interaction
async def interacted(interaction):
    if interaction.command_name == "ping":
        embed = Embed(title="Pong !", description="Le robot répond.", color=0x5865F2)
        await interaction.reply(embeds=[embed], components=[ActionRow(Button.primary("ping:again", "Relancer"))])
    elif interaction.custom_id == "ping:again":
        await interaction.reply_ephemeral(f"Encore là, {interaction.user['username']} !")


bot.run()
`;
}

export type SnippetTopic = "builders" | "modal" | "cogs" | "voice";

export const SNIPPET_TOPICS: ReadonlyArray<{ id: SnippetTopic; title: string; hint: string; command: string }> = [
  {
    id: "builders",
    title: "Builders : commande slash, embed, boutons et menu",
    hint: "SlashCommandBuilder valide localement les noms, descriptions, choix et bornes comme le serveur ; EmbedBuilder, ButtonBuilder et SelectMenuBuilder refusent un champ trop long avant tout envoi.",
    command: "/annonce",
  },
  {
    id: "modal",
    title: "Modales : formulaire popup et champs soumis",
    hint: "showModal ouvre un formulaire de 1 à 5 champs ; la soumission revient par MODAL_SUBMIT, lue par field() ou requireField(), puis la réponse est différée et complétée.",
    command: "/candidature",
  },
  {
    id: "cogs",
    title: "Cogs : découper un gros robot en modules",
    hint: "Un cog regroupe commandes, boutons par préfixe de custom_id, menus, modales et événements ; syncCommands enregistre toutes les commandes de tous les cogs en un seul PUT.",
    command: "/compteur",
  },
  {
    id: "voice",
    title: "Voix : jouer un fichier Ogg Opus dans un salon vocal",
    hint: "joinVoice rend une connexion qui se reconnecte seule (coupure, déplacement par un modérateur, reprise du gateway) ; play cadence les paquets de 20 ms et refuse un paquet hors format.",
    command: "/musique",
  },
];

function header(language: DocLanguage, url: string, imports: string): string {
  if (language === "ts") {
    return `${imports}

const bot = new RcordBot({
  token: process.env.RCORD_BOT_TOKEN ?? "",
  baseUrl: process.env.RCORD_URL ?? "${url}",
  syncCommands: true,
});
`;
  }
  return `import os

${imports}

bot = RcordBot(os.environ["RCORD_BOT_TOKEN"], os.environ.get("RCORD_URL", "${url}"), sync_commands=True)
`;
}

function buildersSnippet(language: DocLanguage, url: string): string {
  if (language === "ts") {
    return `${header(language, url, 'import { ActionRowBuilder, ButtonBuilder, Colors, EmbedBuilder, RcordBot, SelectMenuBuilder, SlashCommandBuilder } from "rcord-bot";')}
bot.commands.command({
  data: new SlashCommandBuilder()
    .setName("annonce")
    .setDescription("Publie une annonce")
    .addStringOption((option) => option.setName("titre").setDescription("Titre").setRequired().setMaxLength(100))
    .addStringOption((option) =>
      option.setName("couleur").setDescription("Couleur").addChoices({ name: "Bleu", value: "bleu" }, { name: "Vert", value: "vert" }),
    ),
  run: async (interaction) => {
    const embed = new EmbedBuilder()
      .setTitle(interaction.requireString("titre"))
      .setDescription("Inscrivez-vous avec les boutons ci-dessous.")
      .setColor(interaction.getString("couleur") === "vert" ? Colors.Green : Colors.Blurple)
      .addFields({ name: "Auteur", value: interaction.userName, inline: true })
      .setTimestamp();
    const buttons = new ActionRowBuilder(
      ButtonBuilder.success("annonce:oui", "Je participe"),
      ButtonBuilder.link("https://example.org/programme", "Programme"),
    );
    const menu = new ActionRowBuilder(
      new SelectMenuBuilder("annonce:creneau").setPlaceholder("Créneau").addOptions({ label: "Matin", value: "matin" }, { label: "Soir", value: "soir" }),
    );
    await interaction.reply({ embeds: [embed], components: [buttons, menu] });
  },
});

bot.commands.button("annonce:oui", (interaction) => interaction.replyEphemeral("Inscription notée !"));
bot.commands.select("annonce:creneau", (interaction) => interaction.replyEphemeral(\`Créneau choisi : \${interaction.values[0]}\`));

await bot.start();
console.log("prêt : tapez /annonce");
`;
  }
  return `${header(language, url, "from rcord_bot import ActionRowBuilder, ButtonBuilder, Colors, EmbedBuilder, Interaction, RcordBot, SelectMenuBuilder, SlashCommandBuilder")}

@bot.slash(
    SlashCommandBuilder("annonce", "Publie une annonce")
    .add_string_option("titre", "Titre", required=True, max_length=100)
    .add_string_option("couleur", "Couleur", choices=[("Bleu", "bleu"), ("Vert", "vert")])
)
async def annonce(interaction: Interaction) -> None:
    embed = (
        EmbedBuilder(interaction.require_string("titre"), "Inscrivez-vous avec les boutons ci-dessous.")
        .set_color(Colors.GREEN if interaction.get_string("couleur") == "vert" else Colors.BLURPLE)
        .add_field("Auteur", interaction.user_name, inline=True)
        .set_timestamp()
    )
    buttons = ActionRowBuilder(ButtonBuilder.success("annonce:oui", "Je participe"), ButtonBuilder.link("https://example.org/programme", "Programme"))
    menu = ActionRowBuilder(SelectMenuBuilder("annonce:creneau", placeholder="Créneau").add_option("Matin", "matin").add_option("Soir", "soir"))
    await interaction.reply(embeds=[embed], components=[buttons, menu])


@bot.button("annonce:oui")
async def participe(interaction: Interaction) -> None:
    await interaction.reply_ephemeral("Inscription notée !")


@bot.select("annonce:creneau")
async def creneau(interaction: Interaction) -> None:
    await interaction.reply_ephemeral(f"Créneau choisi : {interaction.values[0]}")


@bot.on_ready
async def ready(payload: object) -> None:
    print("prêt : tapez /annonce", flush=True)


bot.run()
`;
}

function modalSnippet(language: DocLanguage, url: string): string {
  if (language === "ts") {
    return `${header(language, url, 'import { EmbedBuilder, ModalBuilder, RcordBot, SlashCommandBuilder, TextInputBuilder } from "rcord-bot";')}
bot.commands.command({
  data: new SlashCommandBuilder().setName("candidature").setDescription("Ouvre le formulaire de candidature"),
  run: (interaction) =>
    interaction.showModal(
      new ModalBuilder("candidature", "Candidature").addInputs(
        TextInputBuilder.short("pseudo", "Pseudo").setLength(2, 32),
        TextInputBuilder.paragraph("motivation", "Motivation").setLength(10, 500).setPlaceholder("Pourquoi nous rejoindre ?"),
      ),
    ),
});

bot.commands.modal("candidature", async (interaction) => {
  await interaction.defer({ ephemeral: true });
  const embed = new EmbedBuilder()
    .setTitle(\`Candidature de \${interaction.requireField("pseudo")}\`)
    .setDescription(interaction.requireField("motivation"));
  await interaction.editReply({ content: "Merci, votre candidature est enregistrée.", embeds: [embed] });
});

await bot.start();
console.log("prêt : tapez /candidature");
`;
  }
  return `${header(language, url, "from rcord_bot import EmbedBuilder, Interaction, ModalBuilder, RcordBot, SlashCommandBuilder, TextInputBuilder")}

@bot.slash(SlashCommandBuilder("candidature", "Ouvre le formulaire de candidature"))
async def candidature(interaction: Interaction) -> None:
    await interaction.show_modal(
        ModalBuilder(
            "candidature",
            "Candidature",
            TextInputBuilder("pseudo", "Pseudo", min_length=2, max_length=32),
            TextInputBuilder("motivation", "Motivation", paragraph=True, min_length=10, max_length=500, placeholder="Pourquoi nous rejoindre ?"),
        )
    )


@bot.modal("candidature")
async def recue(interaction: Interaction) -> None:
    await interaction.defer(ephemeral=True)
    embed = EmbedBuilder(f"Candidature de {interaction.require_field('pseudo')}", interaction.require_field("motivation"))
    await interaction.edit_reply("Merci, votre candidature est enregistrée.", embeds=[embed])


@bot.on_ready
async def ready(payload: object) -> None:
    print("prêt : tapez /candidature", flush=True)


bot.run()
`;
}

function cogsSnippet(language: DocLanguage, url: string): string {
  if (language === "ts") {
    return `${header(language, url, 'import { ActionRowBuilder, ButtonBuilder, RcordBot, SlashCommandBuilder } from "rcord-bot";\nimport type { Cog, Interaction } from "rcord-bot";')}
class CounterCog implements Cog<RcordBot> {
  readonly name = "compteur";
  #count = 0;

  readonly commands = [
    {
      data: new SlashCommandBuilder().setName("compteur").setDescription("Affiche un compteur partagé"),
      run: (interaction: Interaction) => interaction.reply(this.view()),
      cooldownMs: 5_000,
    },
  ];

  readonly buttons = [
    {
      prefix: "compteur:plus",
      run: (interaction: Interaction) => {
        this.#count += 1;
        return interaction.update(this.view());
      },
    },
  ];

  view(): { content: string; components: ActionRowBuilder[] } {
    return { content: \`Compteur : \${this.#count}\`, components: [new ActionRowBuilder(ButtonBuilder.primary("compteur:plus", "+1"))] };
  }
}

await bot.addCog(new CounterCog());
await bot.start();
console.log("prêt : tapez /compteur");
`;
  }
  return `${header(language, url, "from rcord_bot import ActionRowBuilder, ButtonBuilder, Cog, Interaction, RcordBot, SlashCommandBuilder, button, slash")}

class CounterCog(Cog):
    name = "compteur"

    def __init__(self) -> None:
        super().__init__()
        self.count = 0

    def row(self) -> ActionRowBuilder:
        return ActionRowBuilder(ButtonBuilder.primary("compteur:plus", "+1"))

    @slash(SlashCommandBuilder("compteur", "Affiche un compteur partagé"), cooldown=5.0)
    async def show(self, interaction: Interaction) -> None:
        await interaction.reply(f"Compteur : {self.count}", components=[self.row()])

    @button("compteur:plus")
    async def plus(self, interaction: Interaction) -> None:
        self.count += 1
        await interaction.update(f"Compteur : {self.count}", components=[self.row()])


@bot.on_ready
async def ready(payload: object) -> None:
    print("prêt : tapez /compteur", flush=True)


async def main() -> None:
    await bot.add_cog(CounterCog())
    await bot.start()


asyncio.run(main())
`.replace("import os\n", "import asyncio\nimport os\n");
}

function voiceSnippet(language: DocLanguage, url: string): string {
  if (language === "ts") {
    return `${header(language, url, 'import { createReadStream } from "node:fs";\nimport { RcordBot, SlashCommandBuilder, oggOpusPackets } from "rcord-bot";')}
bot.commands.command({
  data: new SlashCommandBuilder()
    .setName("musique")
    .setDescription("Joue musique.opus dans un salon vocal")
    .addChannelOption((option) => option.setName("salon").setDescription("Salon vocal").setRequired()),
  run: async (interaction) => {
    await interaction.reply("Lecture en cours…");
    const connection = await bot.joinVoice(interaction.guildId, interaction.getChannelId("salon") ?? "");
    connection.on("disconnect", (info) => console.log(\`voix fermée : \${info.reason}\`));
    const result = await connection.play(oggOpusPackets(createReadStream("musique.opus")));
    await interaction.followUp(\`\${result.sent} trames envoyées.\`);
    connection.disconnect();
  },
});

await bot.start();
console.log("prêt : tapez /musique");
`;
  }
  return `${header(language, url, "from rcord_bot import Interaction, RcordBot, SlashCommandBuilder, ogg_opus_packets")}

@bot.slash(SlashCommandBuilder("musique", "Joue musique.opus dans un salon vocal").add_channel_option("salon", "Salon vocal", required=True))
async def musique(interaction: Interaction) -> None:
    await interaction.reply("Lecture en cours…")
    connection = await bot.join_voice(interaction.guild_id, interaction.get_channel_id("salon") or "")
    connection.on("disconnect", lambda info: print(f"voix fermée : {info.reason}", flush=True))
    result = await connection.play(ogg_opus_packets("musique.opus"))
    await interaction.follow_up(f"{result.sent} trames envoyées.")
    await connection.disconnect()


@bot.on_ready
async def ready(payload: object) -> None:
    print("prêt : tapez /musique", flush=True)


bot.run()
`;
}

export function snippet(topic: SnippetTopic, language: DocLanguage, origin: string): string {
  const url = instanceOrigin(origin);
  switch (topic) {
    case "builders":
      return buildersSnippet(language, url);
    case "modal":
      return modalSnippet(language, url);
    case "cogs":
      return cogsSnippet(language, url);
    case "voice":
      return voiceSnippet(language, url);
  }
}

export type SdkExample = { id: string; since?: "0.4" | "0.5"; title: string; hint: string; functions: readonly string[]; ts: string; python: string };

export const SDK_EXAMPLES: readonly SdkExample[] = [
  {
    id: "context-menu",
    title: "Menus contextuels : clic droit sur un membre ou un message",
    hint: "userCommand et messageCommand (décorateurs @bot.user_command et @bot.message_command en Python) enregistrent un menu du sous-menu Applications ; targetUser, targetMember et targetMessage donnent la cible résolue. Réponse exigée en 3 secondes. syncCommands envoie les menus avec les commandes slash.",
    functions: ["ContextMenuCommandBuilder", "userCommand", "messageCommand", "targetUser", "targetMember", "targetMessage"],
    ts: `bot.commands.userCommand("Profil rapide", async (interaction) => {
  const member = interaction.targetMember;
  await interaction.replyEphemeral(\`\${interaction.targetUser?.username} a \${member?.role_ids.length ?? 0} rôle(s).\`);
});
bot.commands.messageCommand(ContextMenuCommandBuilder.message("Signaler").setDefaultMemberPermissions(Permissions.MANAGE_MESSAGES), (interaction) =>
  interaction.showModal(
    new ModalBuilder(\`signaler:\${interaction.targetMessage?.id}\`, "Signaler un message").addInput(TextInputBuilder.paragraph("motif", "Motif").setMaxLength(200)),
  ),
);`,
    python: `@bot.user_command("Profil rapide")
async def profil(interaction: Interaction) -> None:
    member = interaction.target_member
    name = interaction.target_user["username"] if interaction.target_user else "?"
    await interaction.reply_ephemeral(f"{name} a {len(member['role_ids']) if member else 0} rôle(s).")


@bot.message_command(ContextMenuCommandBuilder.message("Signaler", default_member_permissions=Permissions.MANAGE_MESSAGES))
async def signaler(interaction: Interaction) -> None:
    message = interaction.target_message
    await interaction.show_modal(ModalBuilder(f"signaler:{message['id'] if message else ''}", "Signaler un message", TextInputBuilder("motif", "Motif", paragraph=True, max_length=200)))`,
  },
  {
    id: "defer",
    title: "Réponse différée automatique",
    hint: "autoDefer (auto_defer en Python) diffère la réponse une seconde avant l'échéance (3 s pour un menu, 5 s pour une commande slash) si le gestionnaire n'a pas encore répondu ; reply complète alors le message « réfléchit… ».",
    functions: ["autoDefer", "defer"],
    ts: `bot.commands.command({
  data: new SlashCommandBuilder().setName("rapport").setDescription("Prépare le rapport du serveur"),
  autoDefer: true,
  run: async (interaction) => {
    await sleep(4_500);
    await interaction.reply("Rapport prêt : 12 nouveaux membres cette semaine.");
  },
});`,
    python: `@bot.slash(SlashCommandBuilder("rapport", "Prépare le rapport du serveur"), auto_defer=True)
async def rapport(interaction: Interaction) -> None:
    await asyncio.sleep(4.5)
    await interaction.reply("Rapport prêt : 12 nouveaux membres cette semaine.")`,
  },
  {
    id: "expired",
    title: "Jeton d'interaction expiré",
    hint: "Les suivis et les modifications passent par le jeton de l'interaction, valable 15 minutes ; au-delà, InteractionExpiredError est levée avant tout envoi (et un 404 du serveur devient la même erreur).",
    functions: ["InteractionExpiredError", "followUp"],
    ts: `try {
  await interaction.followUp("Le rapport est prêt.");
} catch (error) {
  if (!(error instanceof InteractionExpiredError)) throw error;
  await bot.sendMessage(interaction.channelId, "Le rapport est prêt.");
}`,
    python: `try:
    await interaction.follow_up("Le rapport est prêt.")
except InteractionExpiredError:
    await bot.send_message(interaction.channel_id, "Le rapport est prêt.")`,
  },
  {
    id: "files",
    title: "Fichiers et images dans un embed",
    hint: "files accepte un chemin, des octets ou un flux, avec nom, texte alternatif et spoiler (10 fichiers au plus) ; chart.url vaut attachment://courbe.png et place l'image dans l'embed.",
    functions: ["AttachmentBuilder", "sendMessage files", "attachment://"],
    ts: `const chart = new AttachmentBuilder("courbe.png", { description: "Courbe des inscriptions" });
await bot.sendMessage(channelId, {
  embeds: [new EmbedBuilder().setTitle("Inscriptions de la semaine").setImage(chart.url)],
  files: [chart, { source: new TextEncoder().encode("42 inscrits"), name: "total.txt", spoiler: true }],
});`,
    python: `chart = AttachmentBuilder("courbe.png", description="Courbe des inscriptions")
await bot.send_message(
    channel_id,
    embeds=[EmbedBuilder("Inscriptions de la semaine").set_image(chart.url)],
    files=[chart, AttachmentBuilder(b"42 inscrits", name="total.txt", spoiler=True)],
)`,
  },
  {
    id: "reply-files",
    title: "Fichiers dans une réponse d'interaction",
    hint: "reply, followUp et editReply prennent aussi files ; une réponse éphémère ne peut pas porter de fichier : le SDK lève EphemeralFilesError avant l'envoi (le serveur refuserait en 40111).",
    functions: ["reply files", "followUp files", "EphemeralFilesError"],
    ts: `await interaction.reply({
  content: "Voici l'export des membres.",
  files: [{ source: new TextEncoder().encode("pseudo;rôle\\nalice;membre"), name: "membres.csv", description: "Export CSV" }],
});
try {
  await interaction.followUp({ content: "Copie privée.", files: [{ source: new TextEncoder().encode("privé"), name: "copie.txt" }] }, { ephemeral: true });
} catch (error) {
  if (!(error instanceof EphemeralFilesError)) throw error;
  await interaction.followUp("Une réponse éphémère ne peut pas porter de fichier.", { ephemeral: true });
}`,
    python: `await interaction.reply("Voici l'export des membres.", files=[AttachmentBuilder("pseudo;rôle\\nalice;membre".encode(), name="membres.csv", description="Export CSV")])
try:
    await interaction.follow_up("Copie privée.", files=[AttachmentBuilder(b"prive", name="copie.txt")], ephemeral=True)
except EphemeralFilesError:
    await interaction.follow_up("Une réponse éphémère ne peut pas porter de fichier.", ephemeral=True)`,
  },
  {
    id: "dm",
    title: "Messages privés",
    hint: "sendDm ouvre la conversation au besoin (openDm) puis envoie du texte seul ; trois refus distincts : aucun serveur commun, blocage, messages privés réservés aux amis. 5 ouvertures par minute et par robot.",
    functions: ["openDm", "sendDm", "DmNoSharedGuildError", "DmBlockedError", "DmClosedError"],
    ts: `try {
  await bot.sendDm(memberId, "Bienvenue sur le serveur !");
} catch (error) {
  if (error instanceof DmClosedError) console.log("ses messages privés sont réservés à ses amis");
  else if (error instanceof DmBlockedError) console.log("le robot est bloqué");
  else if (error instanceof DmNoSharedGuildError) console.log("aucun serveur en commun");
  else throw error;
}`,
    python: `try:
    await bot.send_dm(member_id, "Bienvenue sur le serveur !")
except DmClosedError:
    print("ses messages privés sont réservés à ses amis")
except DmBlockedError:
    print("le robot est bloqué")
except DmNoSharedGuildError:
    print("aucun serveur en commun")`,
  },
  {
    id: "permissions",
    title: "Permissions d'un salon",
    hint: "setPermissions crée ou remplace la surcharge d'un rôle ou d'un membre (le type est déduit), removePermissions la retire, permissionOverwrites les relit ; il faut « Gérer les permissions » dans le salon. L'identifiant du serveur désigne @everyone ; le robot ne peut accorder ou refuser qu'une permission qu'il détient dans le salon, sa catégorie ou le serveur (40112), si bien qu'il peut toujours lever le verrou qu'il a posé.",
    functions: ["setPermissions", "removePermissions", "permissionOverwrites", "permissionNames"],
    ts: `await bot.setPermissions(channelId, moderatorRoleId, { allow: Permissions.SEND_MESSAGES });
await bot.setPermissions(channelId, guildId, { deny: Permissions.SEND_MESSAGES, reason: "Verrouillage pendant l'annonce" });
const locked = await bot.permissionOverwrites(channelId);
console.log(locked.map((overwrite) => \`\${overwrite.type} \${overwrite.id} : \${permissionNames(overwrite.deny).join(", ") || "rien de refusé"}\`));
await bot.removePermissions(channelId, guildId, { reason: "Fin de l'annonce" });`,
    python: `await bot.set_permissions(channel_id, moderator_role_id, allow=Permissions.SEND_MESSAGES)
await bot.set_permissions(channel_id, guild_id, deny=Permissions.SEND_MESSAGES, reason="Verrouillage pendant l'annonce")
locked = await bot.permission_overwrites(channel_id)
print([f"{entry['type']} {entry['id']} : {', '.join(permission_names(entry['deny'])) or 'rien de refusé'}" for entry in locked])
await bot.remove_permissions(channel_id, guild_id, reason="Fin de l'annonce")`,
  },
  {
    id: "timeout",
    title: "Exclusions temporaires",
    hint: "La durée s'écrit 10s, 5m, 2h, 7d (ou un mélange comme 1h30m, ou un nombre de secondes) ; le SDK refuse moins de 10 secondes et plus de 28 jours avant l'envoi. untimeout lève l'exclusion.",
    functions: ["timeout", "untimeout", "parseDuration", "timeoutSeconds"],
    ts: `await bot.timeout(guildId, memberId, "10m", { reason: "Spam répété" });
await bot.untimeout(guildId, memberId, { reason: "Excuses acceptées" });`,
    python: `await bot.timeout(guild_id, member_id, "10m", reason="Spam répété")
await bot.untimeout(guild_id, member_id, reason="Excuses acceptées")`,
  },
  {
    id: "audit-log",
    title: "Journal d'audit et raison des actions",
    hint: "auditLogs parcourt le journal page par page (filtres user, action, target, before, after, limit) ; chaque action accepte reason, envoyée dans l'en-tête X-Audit-Log-Reason (512 caractères au plus).",
    functions: ["auditLogs", "reason"],
    ts: `for await (const entry of bot.auditLogs(guildId, { action: "member_timeout", limit: 10 })) {
  console.log(\`\${entry.actor?.username ?? "?"} → \${entry.target_id} : \${entry.reason ?? "sans raison"}\`);
}`,
    python: `async for entry in bot.audit_logs(guild_id, action="member_timeout", limit=10):
    actor = entry["actor"]["username"] if entry["actor"] else "?"
    print(f"{actor} → {entry['target_id']} : {entry['reason'] or 'sans raison'}")`,
  },
  {
    id: "voice-guilds",
    title: "Voix sur plusieurs serveurs",
    hint: "Une VoiceConnection par serveur : rejoindre un salon d'un autre serveur n'interrompt plus le premier ; la connexion se ferme seule quand le robot quitte le serveur, et une lecture se met en pause pendant une reconnexion.",
    functions: ["joinVoice", "voiceConnections", "play"],
    ts: `const [first, second] = await Promise.all([bot.joinVoice(firstGuildId, firstChannelId), bot.joinVoice(secondGuildId, secondChannelId)]);
const results = await Promise.all([first.play(silence(100)), second.play(silence(100))]);
console.log(\`\${bot.voiceConnections.length} connexions, \${results.map((result) => result.sent).join(" et ")} trames\`);`,
    python: `first, second = await asyncio.gather(bot.join_voice(first_guild_id, first_channel_id), bot.join_voice(second_guild_id, second_channel_id))
results = await asyncio.gather(first.play(silence(100)), second.play(silence(100)))
print(f"{len(bot.voice_connections)} connexions, {' et '.join(str(result.sent) for result in results)} trames")`,
  },
  {
    id: "bulk-delete",
    title: "Suppression groupée",
    hint: "bulkDelete prend 2 à 100 messages (identifiants ou objets, doublons retirés) et refuse localement une liste hors bornes.",
    functions: ["bulkDelete"],
    ts: `const recent = await bot.api.messages(channelId, { limit: 20 });
const removed = await bot.bulkDelete(channelId, recent, { reason: "Nettoyage après un raid" });
console.log(\`\${removed.ids.length} message(s) supprimé(s)\`);`,
    python: `recent = await bot.api.messages(channel_id, limit=20)
removed = await bot.bulk_delete(channel_id, recent, reason="Nettoyage après un raid")
print(f"{len(removed['ids'])} message(s) supprimé(s)")`,
  },
  {
    id: "voice-channels",
    title: "Salons vocaux et catégories",
    hint: "createCategory et createVoiceChannel (limite d'utilisateurs, position, catégorie parente), editChannel et deleteChannel ; « Gérer les salons » est requis.",
    functions: ["createCategory", "createVoiceChannel", "editChannel", "deleteChannel"],
    ts: `const category = await bot.createCategory(guildId, "Vocal", { reason: "Soirée jeux" });
const lounge = await bot.createVoiceChannel(guildId, "Salon détente", { parentId: category.id, userLimit: 5 });
await bot.editChannel(lounge.id, { name: "Salon calme", user_limit: 3 });
await bot.deleteChannel(lounge.id, { reason: "Soirée terminée" });
await bot.deleteChannel(category.id);`,
    python: `category = await bot.create_category(guild_id, "Vocal", reason="Soirée jeux")
lounge = await bot.create_voice_channel(guild_id, "Salon détente", parent_id=category["id"], user_limit=5)
await bot.edit_channel(lounge["id"], name="Salon calme", user_limit=3)
await bot.delete_channel(lounge["id"], reason="Soirée terminée")
await bot.delete_channel(category["id"])`,
  },
  {
    id: "errors",
    title: "Erreurs typées",
    hint: "Chaque refus du serveur devient une exception précise (ForbiddenError, NotFoundError, DmBlockedError, OverwriteRoleAboveError…) avec son statut, son code rcord, le nom du code et une explication.",
    functions: ["RcordApiError", "ForbiddenError", "codeName"],
    ts: `try {
  await bot.kick(guildId, memberId, { reason: "Spam" });
} catch (error) {
  if (!(error instanceof ForbiddenError)) throw error;
  console.log(\`refus \${error.status} \${error.code} \${error.codeName} : \${error.message}\`);
}`,
    python: `try:
    await bot.kick(guild_id, member_id, "Spam")
except ForbiddenError as error:
    print(f"refus {error.status} {error.code} {error.code_name} : {error}")`,
  },
  {
    id: "helpers",
    title: "Durées, horodatages et permissions effectives",
    hint: "parseDuration et formatDuration lisent et écrivent une durée, formatTimestamp produit un horodatage dynamique <t:…:R> affiché à l'heure du lecteur, memberChannelPermissions calcule les permissions d'un membre dans un salon comme le serveur.",
    functions: ["parseDuration", "formatDuration", "formatTimestamp", "memberChannelPermissions"],
    ts: `const pause = parseDuration("1h30m");
const reprise = formatTimestamp(Date.now() + pause * 1000, "R");
await bot.sendMessage(channelId, \`Pause de \${formatDuration(pause)}, reprise \${reprise}.\`);
const granted = await bot.cache.memberChannelPermissions(channelId, memberId);
console.log(hasPermission(granted, Permissions.SEND_MESSAGES) ? "peut écrire" : "lecture seule");`,
    python: `pause = parse_duration("1h30m")
reprise = format_timestamp(time.time() + pause, "R")
await bot.send_message(channel_id, f"Pause de {format_duration(pause)}, reprise {reprise}.")
granted = await bot.cache.member_channel_permissions(channel_id, member_id)
print("peut écrire" if has_permission(granted, Permissions.SEND_MESSAGES) else "lecture seule")`,
  },
  {
    id: "personal-app",
    since: "0.4",
    title: "Applications personnelles : une commande utilisable partout",
    hint: "setIntegrationTypes et setContexts (integration_types et contexts en Python) disent qui installe la commande et où elle sert : guild_install, user_install ; guild, private_channel. L'application doit aussi proposer l'installation par une personne (portail des développeurs, « Installations possibles »). Le robot n'entre nulle part : il reçoit la commande, et seulement elle.",
    functions: ["setIntegrationTypes", "setContexts", "isPersonal", "inPrivateChannel"],
    ts: `bot.commands.command({
  data: new SlashCommandBuilder()
    .setName("memo")
    .setDescription("Met une note en forme")
    .addStringOption((option) => option.setName("note").setDescription("La note").setRequired())
    .setIntegrationTypes("guild_install", "user_install")
    .setContexts("guild", "private_channel"),
  run: async (interaction) => {
    const place = interaction.inPrivateChannel ? "de cette conversation" : "de ce salon";
    await interaction.reply(\`Mémo \${place} : \${interaction.requireString("note")}\`);
  },
});`,
    python: `@bot.slash(
    SlashCommandBuilder("memo", "Met une note en forme", integration_types=["guild_install", "user_install"], contexts=["guild", "private_channel"])
    .add_string_option("note", "La note", required=True)
)
async def memo(interaction: Interaction) -> None:
    place = "de cette conversation" if interaction.in_private_channel else "de ce salon"
    await interaction.reply(f"Mémo {place} : {interaction.require_string('note')}")`,
  },
  {
    id: "sign-in",
    since: "0.4",
    title: "OAuth 2.0 : « Se connecter avec rcord » sur votre site",
    hint: "waitForReturn (wait_for_return) est votre propre code : envoyez la personne vers url par une redirection ordinaire, puis recevez son retour à redirectUri. Rangez state et codeVerifier dans sa session. PKCE en S256 est toujours utilisé, jamais plain ; le secret reste côté serveur, et le SDK ne l'écrit ni dans un journal ni dans une erreur.",
    functions: ["OAuthClient", "start", "readCallback", "exchangeCode", "refresh", "revoke"],
    ts: `const client = new OAuthClient({ baseUrl, clientId, clientSecret, redirectUri });
const { url, state, codeVerifier } = await client.start({ scopes: ["identify"] });
const returned = await waitForReturn(url);
const tokens = await client.exchangeCode(client.readCallback(returned, state), codeVerifier);
const person = await client.user(tokens.accessToken);
console.log(\`Bienvenue \${person.username}\`);
const renewed = await client.refresh(tokens.refreshToken);
await client.revoke(renewed.refreshToken);`,
    python: `client = OAuthClient(base_url, client_id, client_secret=client_secret, redirect_uri=redirect_uri)
started = client.start(["identify"])
returned = await wait_for_return(started.url)
tokens = await client.exchange_code(client.read_callback(returned, started.state), started.code_verifier)
person = await client.user(tokens.access_token)
print(f"Bienvenue {person['username']}")
renewed = await client.refresh(tokens.refresh_token)
await client.revoke(renewed.refresh_token)`,
  },
  {
    id: "layout",
    since: "0.5",
    title: "Composants v2 : un message mis en page",
    hint: "Dès qu'un composant de mise en page est présent, le SDK pose le drapeau IS_COMPONENTS_V2 (32768) : content et embeds restent alors vides, et le drapeau ne se retire plus. 40 composants, 3 niveaux et 4 000 caractères de texte au plus, 10 médias par galerie. Un média est un fichier envoyé avec le message (attachment://nom), jamais une adresse extérieure. attachments: [] retire les fichiers quand le message change.",
    functions: ["ContainerBuilder", "SectionBuilder", "TextDisplayBuilder", "MediaGalleryBuilder", "FileBuilder", "SeparatorBuilder"],
    ts: `const menu = new ContainerBuilder().setAccentColor("#57f287").addText("## Menu du soir").addComponents(
  new SectionBuilder("**Pizza maison**", "Il reste 12 parts.").setThumbnail("attachment://pizza.png", { description: "Une pizza ronde" }),
  new SeparatorBuilder().setSpacing("large"),
  new MediaGalleryBuilder()
    .addItem("attachment://pizza.png", { description: "La pizza vue de près" })
    .addItem("attachment://dessert.png", { description: "Le dessert surprise", spoiler: true }),
  new FileBuilder("attachment://recette.txt"),
  new ActionRowBuilder(ButtonBuilder.success("menu:part", "Réserver une part")),
);
bot.commands.button("menu:part", (interaction) =>
  interaction.update({ components: [new TextDisplayBuilder(\`Part réservée par **\${interaction.user.username}**.\`)], attachments: [] }));
await bot.sendMessage(channelId, { components: [menu], files: [pizza, dessert, recipe] });`,
    python: `menu = ContainerBuilder(accent_color="#57f287").add_text("## Menu du soir").add_components(
    SectionBuilder("**Pizza maison**", "Il reste 12 parts.").set_thumbnail("attachment://pizza.png", description="Une pizza ronde"),
    SeparatorBuilder(spacing="large"),
    MediaGalleryBuilder().add_item("attachment://pizza.png", description="La pizza vue de près").add_item("attachment://dessert.png", description="Le dessert surprise", spoiler=True),
    FileBuilder("attachment://recette.txt"),
    ActionRowBuilder(ButtonBuilder.success("menu:part", "Réserver une part")),
)
@bot.button("menu:part")
async def reserve(interaction: Interaction) -> None:
    await interaction.update(components=[TextDisplayBuilder(f"Part réservée par **{interaction.user['username']}**.")], attachments=[])

await bot.send_message(channel_id, components=[menu], files=[pizza, dessert, recipe])`,
  },
  {
    id: "shards",
    since: "0.5",
    title: "Plusieurs connexions : AutoShardedClient",
    hint: "Pour un robot présent sur beaucoup de serveurs : le client demande à l'instance combien de parts (shards) ouvrir, les démarre deux par deux toutes les 5 secondes et range chaque serveur sur la sienne. Une part coupée reprend seule ; une part refusée n'arrête pas les autres ; un jeton révoqué arrête tout et le dit une fois. READY arrive une seule fois, avec tous les serveurs. Sous 1 000 serveurs, RcordBot suffit.",
    functions: ["AutoShardedClient", "shards", "shardOf", "SHARD_READY", "SHARD_DISCONNECT", "SHARD_ERROR"],
    ts: `const sharded = new AutoShardedClient({ token, baseUrl });
sharded.on("SHARD_READY", ({ shard, ready }) => console.log(\`part \${shard[0]} prête : \${ready.guilds.length} serveur(s)\`));
sharded.on("SHARD_DISCONNECT", ({ shard, reason }) => console.log(\`part \${shard[0]} coupée, elle reprend seule : \${reason}\`));
sharded.on("SHARD_ERROR", ({ shard, error }) => console.log(\`part \${shard[0]} arrêtée, les autres continuent : \${error.message}\`));
sharded.onFatal((error) => console.log(\`robot arrêté : \${error.message}\`));
await sharded.start();
for (const { id, status, latencyMs } of sharded.shards) {
  console.log(\`part \${id} : \${status}, \${latencyMs ?? "?"} ms\`);
}
console.log(\`serveur \${guildId} : part \${sharded.shardOf(guildId)} sur \${sharded.shardCount}\`);
sharded.stop();`,
    python: `sharded = AutoShardedClient(token, base_url)
sharded.add_listener("SHARD_READY", lambda event: print(f"part {event['shard'][0]} prête : {len(event['ready']['guilds'])} serveur(s)"))
sharded.add_listener("SHARD_DISCONNECT", lambda event: print(f"part {event['shard'][0]} coupée, elle reprend seule : {event['reason']}"))
sharded.add_listener("SHARD_ERROR", lambda event: print(f"part {event['shard'][0]} arrêtée, les autres continuent : {event['error']}"))
sharded.on_fatal(lambda error: print(f"robot arrêté : {error}"))
running = asyncio.create_task(sharded.start())
await sharded.wait_until_ready()
for shard in sharded.shards:
    print(f"part {shard.id} : {shard.status}, {shard.latency or '?'} s")
print(f"serveur {guild_id} : part {sharded.shard_of(guild_id)} sur {sharded.shard_count}")
sharded.stop()
await running`,
  },
  {
    id: "shards-split",
    since: "0.5",
    title: "Un robot réparti entre deux programmes",
    hint: "ShardedBotClient n'ouvre que les parts demandées. Tous les programmes donnent le même nombre de parts : un autre nombre est refusé (4017) tant que les anciennes connexions vivent. shardIndex (shard_index en Python) dit quelle part reçoit un serveur ; les messages privés et les commandes personnelles arrivent sur la part 0.",
    functions: ["ShardedBotClient", "shardIndex"],
    ts: `const programA = new ShardedBotClient({ token, baseUrl, shardCount: 2, shardIds: [0] });
const programB = new ShardedBotClient({ token, baseUrl, shardCount: 2, shardIds: [1] });
await Promise.all([programA.start(), programB.start()]);
console.log(\`serveur \${guildId} : programme \${shardIndex(guildId, 2) === 0 ? "A" : "B"}\`);
programA.stop();
programB.stop();`,
    python: `program_a = ShardedBotClient(token, base_url, shard_count=2, shard_ids=[0])
program_b = ShardedBotClient(token, base_url, shard_count=2, shard_ids=[1])
running = asyncio.gather(program_a.start(), program_b.start())
await asyncio.gather(program_a.wait_until_ready(), program_b.wait_until_ready())
print(f"serveur {guild_id} : programme {'A' if shard_index(guild_id, 2) == 0 else 'B'}")
program_a.stop()
program_b.stop()
await running`,
  },
];

export function sdkExample(id: string, language: DocLanguage): string {
  const found = SDK_EXAMPLES.find((example) => example.id === id);
  if (found === undefined) {
    throw new RangeError(`unknown SDK example ${id}`);
  }
  return language === "ts" ? found.ts : found.python;
}

export type MigrationStep = { title: string; detail: string; before: Readonly<Record<DocLanguage, string>>; after: Readonly<Record<DocLanguage, string>> };

export const MIGRATION_STEPS: readonly MigrationStep[] = [
  {
    title: "Durées d'exclusion libres",
    detail: "TimeoutDuration, TIMEOUT_DURATIONS, isTimeoutDuration (timeout_duration en Python) disparaissent : timeout accepte tout nombre de secondes ou un texte comme 10m, de 10 secondes à 28 jours ; null (None) lève toujours l'exclusion, untimeout le dit plus clairement.",
    before: { ts: `await bot.timeout(guildId, memberId, 600, "Spam");
await bot.timeout(guildId, memberId, null);`, python: `await bot.timeout(guild_id, member_id, timeout_duration(600), "Spam")
await bot.timeout(guild_id, member_id, None)` },
    after: { ts: `await bot.timeout(guildId, memberId, "10m", { reason: "Spam" });
await bot.untimeout(guildId, memberId);`, python: `await bot.timeout(guild_id, member_id, "10m", reason="Spam")
await bot.untimeout(guild_id, member_id)` },
  },
  {
    title: "Surcharges de salon",
    detail: "setPermission (set_permission) est remplacé par setPermissions, qui passe par la route /permissions de Discord, déduit le type (rôle ou membre) et accepte une raison ; la lecture rend type \"role\" ou \"member\".",
    before: { ts: `await bot.setPermission(channelId, roleId, "role", Permissions.VIEW_CHANNEL, 0);`, python: `await bot.set_permission(channel_id, role_id, "role", Permissions.VIEW_CHANNEL)` },
    after: { ts: `await bot.setPermissions(channelId, roleId, { allow: Permissions.VIEW_CHANNEL });`, python: `await bot.set_permissions(channel_id, role_id, allow=Permissions.VIEW_CHANNEL)` },
  },
  {
    title: "Erreurs typées",
    detail: "RcordApiError reste la classe mère, mais chaque refus arrive sous une sous-classe (ForbiddenError, NotFoundError, DmBlockedError…) ; message explique le code, le texte brut du serveur passe dans serverMessage (server_message).",
    before: { ts: `if (error instanceof RcordApiError && error.code === 40035) console.log(error.message);`, python: `if isinstance(error, RcordApiError) and error.code == 40035:
    print(error.message)` },
    after: { ts: `if (error instanceof BotTimedOutError) console.log(error.serverMessage);`, python: `if isinstance(error, BotTimedOutError):
    print(error.server_message)` },
  },
  {
    title: "Voix sur plusieurs serveurs",
    detail: "joinVoice ne ferme plus la connexion d'un autre serveur ; play se met en pause pendant une reconnexion au lieu de perdre les trames (whileReconnecting: \"drop\" ou while_reconnecting=\"drop\" pour l'ancien comportement) et PlaybackResult gagne interruptions.",
    before: { ts: `const result = await connection.play(packets);`, python: `result = await connection.play(packets)` },
    after: { ts: `const result = await connection.play(packets, { whileReconnecting: "drop" });`, python: `result = await connection.play(packets, while_reconnecting="drop")` },
  },
  {
    title: "Node.js 22 et plus",
    detail: "Le SDK TypeScript envoie les fichiers par FormData et Blob natifs : engines passe de >=20.3 à >=22. Le SDK Python reste sur Python 3.11 et plus, sans dépendance.",
    before: { ts: ``, python: `` },
    after: { ts: ``, python: `` },
  },
];

export const MIGRATION_04_STEPS: readonly MigrationStep[] = [
  {
    title: "Une interaction peut n'avoir aucun serveur",
    detail: "guild_id manque dans une conversation privée : interaction.guildId (guild_id) vaut alors une chaîne vide, et dmId (dm_id) donne la conversation. Une commande qui n'accepte pas private_channel n'est pas concernée.",
    before: { ts: `const guild = await bot.cache.guild(interaction.guildId);`, python: `guild = await bot.cache.guild(interaction.guild_id)` },
    after: { ts: `const guild = interaction.guildId === "" ? null : await bot.cache.guild(interaction.guildId);`, python: `guild = await bot.cache.guild(interaction.guild_id) if interaction.guild_id else None` },
  },
  {
    title: "Une commande personnelle ne décrit personne",
    detail: "Pas de rôles, de pseudo, de permissions ni de date d'arrivée : targetMember (target_member) est vide et app_permissions vaut 0. Seul le message choisi par un clic droit arrive, avec son texte.",
    before: { ts: `const roles = interaction.targetMember.role_ids;`, python: `roles = interaction.target_member["role_ids"]` },
    after: { ts: `const roles = interaction.targetMember?.role_ids ?? [];`, python: `roles = interaction.target_member["role_ids"] if interaction.target_member else []` },
  },
  {
    title: "Un menu contextuel mal décrit est refusé tout de suite",
    detail: "ContextMenuCommandBuilder vérifie maintenant sa commande dans toJSON (to_dict), comme SlashCommandBuilder : l'erreur BuilderError arrive avant l'envoi, sans attendre le refus du serveur.",
    before: { ts: ``, python: `` },
    after: { ts: ``, python: `` },
  },
];

export const MIGRATION_05_STEPS: readonly MigrationStep[] = [
  {
    title: "Passer à plusieurs connexions",
    detail: "Seule la classe change : commandes, cogs, cache et voix restent les mêmes. READY arrive une fois, quand toutes les parts sont prêtes ; SHARD_READY arrive pour chacune. sessionId (session_id) reste vide, et latencyMs (latency) devient une moyenne.",
    before: { ts: `const bot = new RcordBot({ token, baseUrl });`, python: `bot = RcordBot(token, base_url)` },
    after: { ts: `const bot = new AutoShardedClient({ token, baseUrl });`, python: `bot = AutoShardedClient(token, base_url)` },
  },
  {
    title: "Une mémoire par programme",
    detail: "Un compteur gardé dans une variable ne voit que les serveurs des parts de ce programme. Avec ShardedBotClient réparti entre deux machines, rangez ce qui est commun dans une base.",
    before: { ts: ``, python: `` },
    after: { ts: ``, python: `` },
  },
  {
    title: "Un robot à une seule connexion ne change rien",
    detail: "RcordBot n'envoie pas de part et garde ses règles : deux sessions ouvertes au plus. Tant qu'une connexion avec part vit, une connexion sans part est refusée (4014), et l'inverse aussi (4017) : arrêtez l'ancien programme avant de changer de classe.",
    before: { ts: ``, python: `` },
    after: { ts: ``, python: `` },
  },
];

export const SDK_FEATURES: readonly DocRow[] = [
  { name: "Débit REST", detail: "20 requêtes par 10 secondes et par robot, tenues d'avance par une fenêtre glissante ; un 429 met toutes les requêtes en pause le temps annoncé (retry_after ou Retry-After), puis réessaie. Une réponse d'interaction passe en priorité." },
  { name: "Erreurs", detail: "Une exception typée par refus (ForbiddenError, NotFoundError, DmBlockedError, OverwriteRoleAboveError, EphemeralFilesError…, toutes filles de RcordApiError) avec statut, code rcord, nom du code et explication ; InteractionExpiredError avant tout envoi hors délai ; RcordNetworkError (coupure ou délai dépassé, 15 s par défaut) ; lectures, PUT, PATCH et DELETE réessayés sur 502, 503, 504 et coupure, jamais un POST." },
  { name: "Gateway", detail: "Battement au rythme de Hello, connexion zombie détectée, Resume après coupure, attente exponentielle de 0,5 à 60 s avec gigue, retry_after de 4013 respecté, arrêt net sur 4014 ou jeton refusé ; latence du battement exposée." },
  { name: "Plusieurs connexions", detail: "AutoShardedClient et ShardedBotClient : démarrage cadencé par l'instance, reprise de chaque part à son tour, latence par part (latencies), cache vidé pour une seule part quand elle repart de zéro, voix et présence envoyées par la bonne part. Démarrages restants trop faibles : erreur claire avec le délai, avant toute connexion." },
  { name: "Transport", detail: "Le jeton ne part qu'en https:// et wss://, ou vers la boucle locale (localhost, 127.0.0.0/8, [::1]) ; une adresse http:// vers une autre machine est refusée à la construction du client, sauf allowInsecure / allow_insecure explicite. Aucune redirection suivie, jeton de webhook masqué dans les erreurs, identifiants et segments . ou .. refusés avant l'envoi." },
  { name: "Cache", detail: "Guildes, salons, rôles et membres en LRU bornés, tenus par les événements du gateway, vidés à chaque READY, relus en REST s'ils manquent ; désactivable (cache: false)." },
  { name: "Cogs et routeur", detail: "Commandes slash et sous-commandes, menus contextuels USER et MESSAGE (5 de chaque par portée), autocomplétion, boutons et menus par préfixe de custom_id (le plus long gagne), modales, événements, délais par membre, réponse différée automatique (autoDefer) et message d'erreur éphémère automatique." },
  { name: "Applications personnelles", detail: "Une commande user_install arrive avec integration_type, context, locale, l'identité publique de la personne, les identifiants du salon et du serveur, ses options, et le texte du message visé par un clic droit. Ni historique, ni membres, ni nom de salon ou de serveur, ni rôles, ni permissions. Le jeton sert à répondre, modifier et suivre (5 fois) ; il meurt si la personne part, perd le salon ou retire l'application." },
  { name: "OAuth 2.0", detail: "OAuthClient construit l'adresse d'accord (state et PKCE S256), échange le code, renouvelle et révoque ; plain est refusé, l'adresse de l'instance doit être en https:// (ou locale), et le secret n'apparaît ni dans les erreurs ni dans l'affichage de l'objet." },
  { name: "Composants v2", detail: "ContainerBuilder, SectionBuilder, TextDisplayBuilder, MediaGalleryBuilder, FileBuilder, SeparatorBuilder ; mêmes limites que le serveur, vérifiées avant l'envoi ; app.layout rend l'arbre reçu." },
  { name: "Voix", detail: "Une connexion par serveur, fermée seule quand le robot quitte le serveur ; paquets Opus de 20 ms cadencés à 50 par seconde, mis en pause pendant une reconnexion ; démultiplexeur Ogg Opus intégré, pont ffmpeg facultatif (fichier ou PCM) ; suivi d'un déplacement, arrêt sur refus définitif (40087, 40088, 40032, 40035) ; stop interrompt aussi une source bloquée." },
];

export const REST_ROUTES: readonly DocRoute[] = [
  { method: "GET", path: "/users/me", who: "Robot", summary: "Le compte du robot." },
  { method: "GET", path: "/gateway/bot", who: "Robot", summary: "{ url, shards, session_start_limit: { total, remaining, reset_after, max_concurrency } } : le nombre de parts conseillé (une par tranche de 1 000 serveurs) et les démarrages restants, reset_after en millisecondes. 403 pour une personne." },
  { method: "GET", path: "/guilds", who: "Robot", summary: "Les serveurs où le robot est installé." },
  { method: "GET", path: "/guilds/{id}/channels", who: "Robot", summary: "Les salons visibles par le robot." },
  { method: "GET", path: "/guilds/{id}/members", who: "Robot", summary: "Les membres du serveur." },
  { method: "GET", path: "/guilds/{id}/roles", who: "Robot", summary: "Les rôles du serveur." },
  { method: "GET · POST", path: "/channels/{id}/messages", who: "Robot", summary: "Lire et publier ; embeds et composants réservés aux robots. flags: 32768 (IS_COMPONENTS_V2) : components porte toute la mise en page, content et embeds restent vides (40200) ; médias du message ou du relais seulement (40201) ; le drapeau ne se retire plus (40202)." },
  { method: "PATCH · DELETE", path: "/channels/{id}/messages/{message_id}", who: "Robot", summary: "Modifier ou supprimer un message." },
  { method: "POST", path: "/channels/{id}/typing", who: "Robot", summary: "Indicateur « est en train d'écrire »." },
  { method: "GET", path: "/channels/{id} · /channels/{id}/messages/{message_id}", who: "Robot", summary: "Un salon visible ou un message ; sans MESSAGE_CONTENT, le texte d'autrui est vidé." },
  { method: "GET", path: "/guilds/{id}/members/{user_id}", who: "Robot", summary: "Un membre : rôles, pseudo et fin d'exclusion temporaire." },
  { method: "PUT · DELETE", path: "/guilds/{id}/members/{user_id}/roles/{role_id}", who: "Robot", summary: "Attribuer ou retirer un rôle sous le sien, dont il détient toutes les permissions." },
  { method: "DELETE · PUT", path: "/guilds/{id}/members/{user_id} · /guilds/{id}/bans/{user_id}", who: "Robot", summary: "Expulser ou bannir un membre placé sous le robot (KICK_MEMBERS, BAN_MEMBERS)." },
  { method: "PATCH", path: "/guilds/{id}/members/{user_id}/timeout", who: "Robot", summary: "Exclusion temporaire de 10 secondes à 28 jours (duration_secs, 0 ou null pour lever) ; MODERATE_MEMBERS, dans la hiérarchie." },
  { method: "POST · PATCH · DELETE", path: "/guilds/{id}/channels · /channels/{id}", who: "Robot", summary: "Créer, modifier ou supprimer un salon qu'il voit (MANAGE_CHANNELS) : tickets." },
  { method: "PUT · DELETE", path: "/channels/{id}/permissions/{target_id}", who: "Robot", summary: "Surcharge d'un rôle (type 0) ou d'un membre (type 1) : « Gérer les permissions » dans le salon, bits détenus seulement (40112), MANAGE_ROLES réservé aux administrateurs (40113), rôle sous le sien (40114)." },
  { method: "PUT · DELETE", path: "/channels/{id}/overwrites/{target_id}", who: "Robot", summary: "Ancienne forme des réglages d'un salon (target_kind), mêmes règles." },
  { method: "POST", path: "/users/@me/channels", who: "Robot", summary: "Ouvrir un message privé { recipient_id } : serveur commun (40106), pas de blocage (40107), MP ouverts (40108), 5 ouvertures par minute ; POST /dms/{id}/messages en texte seul." },
  { method: "POST · GET", path: "/channels/{id}/messages/{message_id}/threads · /threads/{id}/messages", who: "Robot", summary: "Fils de discussion." },
  { method: "PUT · DELETE", path: "/channels/{id}/messages/{message_id}/reactions/{emoji}", who: "Robot", summary: "Réactions ; un robot ne peut pas ajouter de Super Réaction (?burst=true refusé, 40141). Épingles par /channels/{id}/pins/{message_id}." },
  { method: "GET · POST · DELETE", path: "/guilds/{id}/webhooks · /webhooks/{id}", who: "Robot", summary: "Webhooks du serveur (MANAGE_WEBHOOKS)." },
  { method: "POST", path: "/channels/{id}/messages/bulk-delete", who: "Robot", summary: "Purge de 2 à 100 messages (MANAGE_MESSAGES)." },
  { method: "POST · PATCH · DELETE", path: "/guilds/{id}/roles[/{role_id}]", who: "Robot", summary: "Créer, modifier ou supprimer un rôle placé sous le sien ; GET /guilds/{id}/member-roles donne les rôles de chaque membre." },
  { method: "PATCH", path: "/guilds/{id}/members/{user_id} · …/nick", who: "Robot", summary: "Fin d'exclusion temporaire (communication_disabled_until) ou pseudo d'un membre." },
  { method: "GET", path: "/guilds/{id}/bans · /guilds/{id}/timeouts", who: "Robot", summary: "Bannissements (BAN_MEMBERS) et exclusions en cours." },
  { method: "PATCH", path: "/guilds/{id}/voice-states/{user_id}", who: "Robot", summary: "Rendre muet, sourd, déplacer ou déconnecter un membre en vocal (jamais le robot lui-même)." },
  { method: "GET", path: "/guilds/{id}/audit-logs", who: "Robot", summary: "Journal d'audit filtrable (action_type, user_id, target_id, before, after, limit) ; VIEW_AUDIT_LOG. Toute action accepte l'en-tête X-Audit-Log-Reason (UTF-8 encodé en URL, 512 caractères)." },
  { method: "GET · POST · DELETE", path: "/guilds/{id}/invites[/{code}]", who: "Robot", summary: "Invitations du serveur (max_uses, ttl_secs)." },
  { method: "GET", path: "/channels/{id}/permissions · /channels/{id}/overwrites · /guilds/{id}/overwrites", who: "Robot", summary: "Permissions effectives du robot et réglages des salons ; POST /channels/{id}/sync-permissions réaligne sur la catégorie." },
  { method: "GET · PATCH", path: "/channels/{id}/threads · /threads/{id}", who: "Robot", summary: "Lister, lire, renommer ou archiver un fil." },
  { method: "GET · DELETE", path: "/channels/{id}/messages/{message_id}/reactions", who: "Robot", summary: "Qui a réagi, par emoji et par sorte (burst : true pour les Super Réactions, aussi lisible en ?burst=true sur …/reactions/{emoji}) ; tout effacer (MANAGE_MESSAGES). GET /channels/{id}/pins liste les épingles." },
  { method: "GET · PUT", path: "/applications/{id}/commands[?guild_id=]", who: "Robot", summary: "Commandes slash (type 1, 50 au plus) et menus contextuels USER (2) et MESSAGE (3), 5 de chaque par portée ; default_member_permissions, integration_types (guild_install, user_install) et contexts (guild, private_channel)." },
  { method: "GET · POST · DELETE", path: "/users/@me/applications[/{id}]", who: "Personne", summary: "Applications installées pour soi : 50 au plus. Un robot n'y a pas accès ; il ne sait ni qui l'a installé, ni combien de personnes." },
  { method: "POST", path: "/interactions/{id}/{token}/callback", who: "Aucune", summary: "Réponse à une interaction dans les 5 secondes (3 pour un menu contextuel), une seule fois ; multipart/form-data (payload_json, files[n]) pour joindre des fichiers, jamais à une réponse éphémère (40111). Commande personnelle : la réponse publique suit les droits de la personne ; 40196 si elle est refusée, sans la raison." },
  { method: "PATCH · DELETE", path: "/interactions/{id}/{token}/messages/@original", who: "Aucune", summary: "Compléter ou supprimer la réponse (« réfléchit… » compris), pendant 15 minutes." },
  { method: "POST", path: "/interactions/{id}/{token}/followups", who: "Aucune", summary: "Messages de suivi publics ou éphémères, 10 au plus ; 5 pour une commande personnelle." },
  { method: "PATCH", path: "/applications/{id}/activity", who: "Personne", summary: "Déclarer l'activité embarquée de l'application { entry_url, description, max_players, enabled } : HTTPS strict sur un nom public, sans port, identifiants ni fragment (40119) ; l'administrateur de l'instance approuve l'adresse exacte." },
  { method: "POST", path: "/activities/codes/exchange", who: "Robot", summary: "Échanger le code remis par authorize() du SDK rcord-embedded-app { code } contre l'identité vérifiée du participant (60 secondes, usage unique, lié à l'application ; 40121 sinon)." },
  { method: "POST", path: "/oauth2/token", who: "Application", summary: "« Se connecter avec rcord » : échanger un code (60 secondes, une fois) ou un jeton de rafraîchissement (une fois, 30 jours) contre { access_token, refresh_token, scope } ; formulaire seulement, secret en Basic ou dans le corps, code_verifier obligatoire sans secret. Relire scope : la personne a pu refuser un droit. Le code arrive par une redirection vers votre adresse : une page qui ouvre l'accord dans une petite fenêtre ne reçoit rien par window.opener." },
  { method: "POST", path: "/oauth2/token/revoke", who: "Application", summary: "Fermer la connexion d'un jeton OAuth { token } ; 200 même s'il est inconnu." },
  { method: "GET", path: "/oauth2/users/@me", who: "Jeton OAuth", summary: "identify : identifiant, noms, avatar, bannière ; email et verified si la personne l'a accepté et que son adresse est vérifiée." },
  { method: "GET", path: "/oauth2/users/@me/guilds · …/guilds/{id}/member", who: "Jeton OAuth", summary: "guilds et guilds.members.read : les serveurs de la personne, puis son pseudo et ses rôles dans l'un d'eux. Aucun autre chemin n'accepte un jeton OAuth (403)." },
  { method: "POST", path: "/webhooks/{id}/{token}", who: "Aucune", summary: "Webhook entrant : 5 envois par 5 secondes." },
  { method: "GET · POST", path: "/guilds/{id}/automations", who: "Personne", summary: "Automatisations sans code (« Gérer le serveur »)." },
];

export const GATEWAY_OPCODES: readonly DocRow[] = [
  { name: "0 Dispatch", detail: "Événement serveur → client (READY, MESSAGE_CREATE, INTERACTION_CREATE…), avec son numéro de séquence s." },
  { name: "1 Heartbeat", detail: "Battement envoyé toutes les heartbeat_interval ms avec la dernière séquence ; deux intervalles manqués ferment en 4009." },
  { name: "2 Identify", detail: "{ token: \"Bot <jeton>\", intents, shard? } dans les 3 secondes qui suivent Hello. shard: [numéro, nombre] ouvre une part : elle reçoit les serveurs où (guild_id >> 22) % nombre vaut son numéro, et la part 0 reçoit aussi les messages privés et les commandes personnelles. 64 parts au plus par défaut." },
  { name: "4 Voice State Update", detail: "{ guild_id, channel_id, self_mute, self_deaf } : rejoindre, changer de salon ou quitter (channel_id: null) ; réponse VOICE_SERVER_UPDATE ou VOICE_STATE_REFUSED. Avec des parts, sur la connexion du serveur visé (40203 sinon)." },
  { name: "6 Resume", detail: "{ token, session_id, seq } : rejoue les événements manqués pendant 120 secondes." },
  { name: "7 Reconnect", detail: "Le serveur va fermer : rouvrir puis reprendre (Resume)." },
  { name: "9 Invalid Session", detail: "Jeton refusé ou reprise impossible : refaire Identify, ou s'arrêter si le jeton est révoqué." },
  { name: "10 Hello", detail: "Premier message reçu : heartbeat_interval en millisecondes." },
  { name: "11 Heartbeat ACK", detail: "Accusé de chaque battement ; son absence signale une connexion morte." },
];

export const CLOSE_CODES: readonly DocRow[] = [
  { name: "4008", detail: "Plus de 120 trames par minute : ralentir." },
  { name: "4009", detail: "Battements manqués : rouvrir et reprendre." },
  { name: "4010", detail: "Session en retard ou reprise ailleurs : rouvrir et reprendre." },
  { name: "4013", detail: "Identify trop rapprochés : attendre retry_after secondes (raison de la fermeture)." },
  { name: "4014", detail: "Deux sessions déjà ouvertes pour ce robot (seize sockets pour un compte humain), ou robot déjà connecté avec des parts : ne pas réessayer en boucle." },
  { name: "4015", detail: "Part refusée : numéro ou nombre hors limites, ou réglage que rcord ne suit pas. La raison dit lequel ; ne pas réessayer sans le corriger." },
  { name: "4016", detail: "Une autre connexion a pris cette part, à l'instant ou pendant une coupure : s'arrêter, elle reçoit la suite sans perte." },
  { name: "4017", detail: "Ce robot est encore connecté avec un autre nombre de parts, ou sans part : fermer ces connexions, puis réessayer après retry_after secondes." },
];

export const EMBED_FIELDS: readonly DocRow[] = [
  { name: "title", detail: "256 caractères" },
  { name: "description", detail: "4 096 caractères" },
  { name: "url", detail: "lien https://" },
  { name: "color", detail: "entier RGB de 0 à 16 777 215 (0x5865F2…)" },
  { name: "fields[]", detail: "25 au plus : name (256), value (1 024), inline" },
  { name: "footer.text", detail: "2 048 caractères" },
  { name: "thumbnail.url · image.url", detail: "média de l'instance ou https:// public, ré-encodé par le serveur" },
  { name: "author", detail: "{ name (256, une ligne), url? https://, icon_url? }" },
  { name: "footer.icon_url", detail: "même règle que les images" },
  { name: "timestamp", detail: "millisecondes Unix, affiché à l'heure du lecteur" },
  { name: "Total", detail: "10 embeds et 6 000 caractères par message" },
];

export const COMPONENT_FIELDS: readonly DocRow[] = [
  { name: "Rangée", detail: "{ components: [...] } : 5 rangées par message, 5 boutons ou un seul menu par rangée" },
  { name: "Bouton", detail: "{ type: \"button\", style: primary | secondary | success | danger, label?, emoji?, custom_id, disabled? }" },
  { name: "Bouton lien", detail: "{ type: \"button\", style: \"link\", url: \"https://…\", label } sans custom_id" },
  { name: "Menu", detail: "{ type: \"select\", custom_id, placeholder?, options: [{ label, value, description?, default? }] (1 à 25), min_values?, max_values? }" },
  { name: "custom_id", detail: "unique dans le message, 100 caractères au plus ; renvoyé dans INTERACTION_CREATE" },
  { name: "Menus d'entités", detail: "{ type: \"user_select\" | \"role_select\" | \"mentionable_select\" | \"channel_select\", custom_id, placeholder?, min_values?, max_values? (25) }" },
  { name: "Réponse", detail: "channel_message (ephemeral? pour « Visible uniquement par vous ») ou update_message pour un clic" },
  { name: "Différé", detail: "deferred_channel_message (« réfléchit… », ephemeral?) puis PATCH …/messages/@original ; deferred_update_message pour un clic" },
  { name: "Modale", detail: "{ type: \"modal\", data: { custom_id, title (45), components: 1 à 5 { custom_id, label (45), style: short | paragraph, placeholder?, value?, required?, min_length?, max_length? (4 000) } } }" },
  { name: "Autocomplétion", detail: "option autocomplete: true, réponse autocomplete_result { choices: [{ name, value }] } (25) dans les 3 secondes" },
];

export const VOICE_STEPS: readonly DocRow[] = [
  { name: "1. Rejoindre", detail: "Opcode 4 avec guild_id et channel_id : VIEW_CHANNEL, CONNECT et SPEAK exigés, deux robots par salon et seize par instance." },
  { name: "2. Ticket", detail: "VOICE_SERVER_UPDATE : endpoint /api/v1/voice/bot, ticket à usage unique valable 60 secondes." },
  { name: "3. Connexion", detail: "WebSocket, premier message { op: \"hello\", token: \"Bot <jeton>\", ticket }, réponse { op: \"ready\", mode }." },
  { name: "4. Audio", detail: "Messages binaires : un paquet Opus de 20 ms (1 276 octets au plus), 50 par seconde ; le robot n'entend jamais le salon." },
  { name: "5. Départ", detail: "Opcode 4 avec channel_id: null ; fermer le gateway ou perdre SPEAK retire aussi le robot du salon." },
];
