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

export const SDK_FEATURES: readonly DocRow[] = [
  { name: "Débit REST", detail: "20 requêtes par 10 secondes et par robot, tenues d'avance par une fenêtre glissante ; un 429 met toutes les requêtes en pause le temps annoncé (retry_after ou Retry-After), puis réessaie. Une réponse d'interaction passe en priorité." },
  { name: "Erreurs", detail: "RcordApiError (statut, code rcord, retryAfter), RcordNetworkError (coupure ou délai dépassé, 15 s par défaut) ; lectures, PUT, PATCH et DELETE réessayés sur 502, 503, 504 et coupure, jamais un POST." },
  { name: "Gateway", detail: "Battement au rythme de Hello, connexion zombie détectée, Resume après coupure, attente exponentielle de 0,5 à 60 s avec gigue, retry_after de 4013 respecté, arrêt net sur 4014 ou jeton refusé ; latence du battement exposée." },
  { name: "Transport", detail: "Le jeton ne part qu'en https:// et wss://, ou vers la boucle locale (localhost, 127.0.0.0/8, [::1]) ; une adresse http:// vers une autre machine est refusée à la construction du client, sauf allowInsecure / allow_insecure explicite. Aucune redirection suivie, jeton de webhook masqué dans les erreurs, identifiants et segments . ou .. refusés avant l'envoi." },
  { name: "Cache", detail: "Guildes, salons, rôles et membres en LRU bornés, tenus par les événements du gateway, vidés à chaque READY, relus en REST s'ils manquent ; désactivable (cache: false)." },
  { name: "Cogs et routeur", detail: "Commandes slash et sous-commandes, autocomplétion, boutons et menus par préfixe de custom_id (le plus long gagne), modales, événements, délais par membre et message d'erreur éphémère automatique." },
  { name: "Voix", detail: "Paquets Opus de 20 ms cadencés à 50 par seconde ; démultiplexeur Ogg Opus intégré, pont ffmpeg facultatif (fichier ou PCM) ; reconnexion après coupure, suivi d'un déplacement, arrêt sur refus définitif (40087, 40088, 40032, 40035)." },
];

export const REST_ROUTES: readonly DocRoute[] = [
  { method: "GET", path: "/users/me", who: "Robot", summary: "Le compte du robot." },
  { method: "GET", path: "/guilds", who: "Robot", summary: "Les serveurs où le robot est installé." },
  { method: "GET", path: "/guilds/{id}/channels", who: "Robot", summary: "Les salons visibles par le robot." },
  { method: "GET", path: "/guilds/{id}/members", who: "Robot", summary: "Les membres du serveur." },
  { method: "GET", path: "/guilds/{id}/roles", who: "Robot", summary: "Les rôles du serveur." },
  { method: "GET · POST", path: "/channels/{id}/messages", who: "Robot", summary: "Lire et publier ; embeds et composants réservés aux robots." },
  { method: "PATCH · DELETE", path: "/channels/{id}/messages/{message_id}", who: "Robot", summary: "Modifier ou supprimer un message." },
  { method: "POST", path: "/channels/{id}/typing", who: "Robot", summary: "Indicateur « est en train d'écrire »." },
  { method: "GET", path: "/channels/{id} · /channels/{id}/messages/{message_id}", who: "Robot", summary: "Un salon visible ou un message ; sans MESSAGE_CONTENT, le texte d'autrui est vidé." },
  { method: "GET", path: "/guilds/{id}/members/{user_id}", who: "Robot", summary: "Un membre : rôles, pseudo et fin d'exclusion temporaire." },
  { method: "PUT · DELETE", path: "/guilds/{id}/members/{user_id}/roles/{role_id}", who: "Robot", summary: "Attribuer ou retirer un rôle sous le sien, dont il détient toutes les permissions." },
  { method: "DELETE · PUT", path: "/guilds/{id}/members/{user_id} · /guilds/{id}/bans/{user_id}", who: "Robot", summary: "Expulser ou bannir un membre placé sous le robot (KICK_MEMBERS, BAN_MEMBERS)." },
  { method: "PATCH", path: "/guilds/{id}/members/{user_id}/timeout", who: "Robot", summary: "Exclusion temporaire (MODERATE_MEMBERS), dans la hiérarchie." },
  { method: "POST · PATCH · DELETE", path: "/guilds/{id}/channels · /channels/{id}", who: "Robot", summary: "Créer, modifier ou supprimer un salon qu'il voit (MANAGE_CHANNELS) : tickets." },
  { method: "PUT · DELETE", path: "/channels/{id}/overwrites/{target_id}", who: "Robot", summary: "Réglages d'un salon visible, limités aux permissions qu'il détient." },
  { method: "POST · GET", path: "/channels/{id}/messages/{message_id}/threads · /threads/{id}/messages", who: "Robot", summary: "Fils de discussion." },
  { method: "PUT · DELETE", path: "/channels/{id}/messages/{message_id}/reactions/{emoji}", who: "Robot", summary: "Réactions ; épingles par /channels/{id}/pins/{message_id}." },
  { method: "GET · POST · DELETE", path: "/guilds/{id}/webhooks · /webhooks/{id}", who: "Robot", summary: "Webhooks du serveur (MANAGE_WEBHOOKS)." },
  { method: "POST", path: "/channels/{id}/messages/bulk-delete", who: "Robot", summary: "Purge de 2 à 100 messages (MANAGE_MESSAGES)." },
  { method: "POST · PATCH · DELETE", path: "/guilds/{id}/roles[/{role_id}]", who: "Robot", summary: "Créer, modifier ou supprimer un rôle placé sous le sien ; GET /guilds/{id}/member-roles donne les rôles de chaque membre." },
  { method: "PATCH", path: "/guilds/{id}/members/{user_id} · …/nick", who: "Robot", summary: "Fin d'exclusion temporaire (communication_disabled_until) ou pseudo d'un membre." },
  { method: "GET", path: "/guilds/{id}/bans · /guilds/{id}/timeouts", who: "Robot", summary: "Bannissements (BAN_MEMBERS) et exclusions en cours." },
  { method: "PATCH", path: "/guilds/{id}/voice-states/{user_id}", who: "Robot", summary: "Rendre muet, sourd, déplacer ou déconnecter un membre en vocal (jamais le robot lui-même)." },
  { method: "GET", path: "/guilds/{id}/audit-logs", who: "Robot", summary: "Journal d'audit filtrable (action_type, actor_id, target_id, before, limit) ; VIEW_AUDIT_LOG." },
  { method: "GET · POST · DELETE", path: "/guilds/{id}/invites[/{code}]", who: "Robot", summary: "Invitations du serveur (max_uses, ttl_secs)." },
  { method: "GET", path: "/channels/{id}/permissions · /channels/{id}/overwrites · /guilds/{id}/overwrites", who: "Robot", summary: "Permissions effectives du robot et réglages des salons ; POST /channels/{id}/sync-permissions réaligne sur la catégorie." },
  { method: "GET · PATCH", path: "/channels/{id}/threads · /threads/{id}", who: "Robot", summary: "Lister, lire, renommer ou archiver un fil." },
  { method: "GET · DELETE", path: "/channels/{id}/messages/{message_id}/reactions", who: "Robot", summary: "Qui a réagi, par emoji ; tout effacer (MANAGE_MESSAGES). GET /channels/{id}/pins liste les épingles." },
  { method: "GET · PUT", path: "/applications/{id}/commands[?guild_id=]", who: "Robot", summary: "Commandes slash globales ou d'un serveur (50 au plus)." },
  { method: "POST", path: "/interactions/{id}/{token}/callback", who: "Aucune", summary: "Réponse à une interaction dans les 5 secondes, une seule fois." },
  { method: "PATCH · DELETE", path: "/interactions/{id}/{token}/messages/@original", who: "Aucune", summary: "Compléter ou supprimer la réponse (« réfléchit… » compris), pendant 15 minutes." },
  { method: "POST", path: "/interactions/{id}/{token}/followups", who: "Aucune", summary: "Messages de suivi publics ou éphémères, 10 au plus." },
  { method: "POST", path: "/webhooks/{id}/{token}", who: "Aucune", summary: "Webhook entrant : 5 envois par 5 secondes." },
  { method: "GET · POST", path: "/guilds/{id}/automations", who: "Personne", summary: "Automatisations sans code (« Gérer le serveur »)." },
];

export const GATEWAY_OPCODES: readonly DocRow[] = [
  { name: "0 Dispatch", detail: "Événement serveur → client (READY, MESSAGE_CREATE, INTERACTION_CREATE…), avec son numéro de séquence s." },
  { name: "1 Heartbeat", detail: "Battement envoyé toutes les heartbeat_interval ms avec la dernière séquence ; deux intervalles manqués ferment en 4009." },
  { name: "2 Identify", detail: "{ token: \"Bot <jeton>\", intents } dans les 10 secondes qui suivent Hello." },
  { name: "4 Voice State Update", detail: "{ guild_id, channel_id, self_mute, self_deaf } : rejoindre, changer de salon ou quitter (channel_id: null) ; réponse VOICE_SERVER_UPDATE ou VOICE_STATE_REFUSED." },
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
  { name: "4014", detail: "Deux sessions déjà ouvertes pour ce robot (seize sockets pour un compte humain) : ne pas réessayer en boucle." },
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
  { name: "Menus d'entités", detail: "{ type: \"user_select\" | \"role_select\" | \"channel_select\", custom_id, placeholder?, min_values?, max_values? (25) }" },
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
