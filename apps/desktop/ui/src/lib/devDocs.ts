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

export const REST_ROUTES: readonly DocRoute[] = [
  { method: "GET", path: "/users/me", who: "Robot", summary: "Le compte du robot." },
  { method: "GET", path: "/guilds", who: "Robot", summary: "Les serveurs où le robot est installé." },
  { method: "GET", path: "/guilds/{id}/channels", who: "Robot", summary: "Les salons visibles par le robot." },
  { method: "GET", path: "/guilds/{id}/members", who: "Robot", summary: "Les membres du serveur." },
  { method: "GET", path: "/guilds/{id}/roles", who: "Robot", summary: "Les rôles du serveur." },
  { method: "GET · POST", path: "/channels/{id}/messages", who: "Robot", summary: "Lire et publier ; embeds et composants réservés aux robots." },
  { method: "PATCH · DELETE", path: "/channels/{id}/messages/{message_id}", who: "Robot", summary: "Modifier ou supprimer un message." },
  { method: "POST", path: "/channels/{id}/typing", who: "Robot", summary: "Indicateur « est en train d'écrire »." },
  { method: "GET · PUT", path: "/applications/{id}/commands[?guild_id=]", who: "Robot", summary: "Commandes slash globales ou d'un serveur (50 au plus)." },
  { method: "POST", path: "/interactions/{id}/{token}/callback", who: "Aucune", summary: "Réponse à une interaction dans les 5 secondes, une seule fois." },
  { method: "POST", path: "/webhooks/{id}/{token}", who: "Aucune", summary: "Webhook entrant : 5 envois par 5 secondes." },
  { method: "GET · POST", path: "/guilds/{id}/automations", who: "Personne", summary: "Automatisations sans code (« Gérer le serveur »)." },
];

export const GATEWAY_OPCODES: readonly DocRow[] = [
  { name: "0 Dispatch", detail: "Événement serveur → client (READY, MESSAGE_CREATE, INTERACTION_CREATE…), avec son numéro de séquence s." },
  { name: "1 Heartbeat", detail: "Battement envoyé toutes les heartbeat_interval ms avec la dernière séquence ; deux intervalles manqués ferment en 4009." },
  { name: "2 Identify", detail: "{ token: \"Bot <jeton>\", intents } dans les 10 secondes qui suivent Hello." },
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
  { name: "4014", detail: "Deux sessions déjà ouvertes pour ce robot : ne pas réessayer en boucle." },
];

export const EMBED_FIELDS: readonly DocRow[] = [
  { name: "title", detail: "256 caractères" },
  { name: "description", detail: "4 096 caractères" },
  { name: "url", detail: "lien https://" },
  { name: "color", detail: "entier RGB de 0 à 16 777 215 (0x5865F2…)" },
  { name: "fields[]", detail: "25 au plus : name (256), value (1 024), inline" },
  { name: "footer.text", detail: "2 048 caractères" },
  { name: "thumbnail.url", detail: "média de l'instance ou https:// public, ré-encodé par le serveur" },
  { name: "Total", detail: "10 embeds et 6 000 caractères par message" },
];

export const COMPONENT_FIELDS: readonly DocRow[] = [
  { name: "Rangée", detail: "{ components: [...] } : 5 rangées par message, 5 boutons ou un seul menu par rangée" },
  { name: "Bouton", detail: "{ type: \"button\", style: primary | secondary | success | danger, label?, emoji?, custom_id, disabled? }" },
  { name: "Bouton lien", detail: "{ type: \"button\", style: \"link\", url: \"https://…\", label } sans custom_id" },
  { name: "Menu", detail: "{ type: \"select\", custom_id, placeholder?, options: [{ label, value, description?, default? }] (1 à 25), min_values?, max_values? }" },
  { name: "custom_id", detail: "unique dans le message, 100 caractères au plus ; renvoyé dans INTERACTION_CREATE" },
  { name: "Réponse", detail: "channel_message (ephemeral? pour « Visible uniquement par vous ») ou update_message pour un clic" },
];
