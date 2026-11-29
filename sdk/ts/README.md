# rcord-bot (TypeScript)

SDK officiel et léger pour écrire un robot rcord en TypeScript ou JavaScript, sans aucune dépendance d'exécution : `fetch` et `WebSocket` natifs. Il gère l'authentification `Bot <jeton>`, la gateway (battement automatique, reprise de session, reconnexion exponentielle), les commandes slash (`registerCommands`), les écouteurs typés (`onReady`, `onMessage`, `onInteraction`), les constructeurs d'embeds, de boutons et de menus, et les réponses aux interactions (`reply`, `replyEphemeral`, `update`).

## Environnement

- Node 22 ou plus : `fetch` et `WebSocket` globaux. Node 22.18 ou plus (ou 23.6) exécute aussi un fichier `.ts` directement.
- Node 20 : lancer avec `--experimental-websocket`, ou passer `createSocket: (url) => new MaWebSocket(url)` au constructeur.

## Installation

```bash
cd chemin/vers/rcord/sdk/ts && npm install && npm run build
cd mon-robot && npm install chemin/vers/rcord/sdk/ts
```

## Exemple

`examples/starter-bot.ts` répond à `/ping` par un embed (latence, demandeur, essai) et deux boutons : « Relancer » met le message à jour, « Merci » répond en éphémère.

```bash
RCORD_URL="https://pi.local" RCORD_BOT_TOKEN="votre-jeton" node examples/starter-bot.ts
```

```powershell
$env:RCORD_URL = "https://pi.local"; $env:RCORD_BOT_TOKEN = "votre-jeton"; node examples/starter-bot.ts
```

```ts
import { ActionRowBuilder, ButtonBuilder, EmbedBuilder, Intents, RcordBot } from "rcord-bot";

const bot = new RcordBot({ token, baseUrl: "https://pi.local", intents: Intents.GUILDS | Intents.GUILD_MESSAGES });
bot.onReady(() => bot.registerCommands([{ name: "ping", description: "Mesure la latence" }]));
bot.onInteraction(async (interaction) => {
  if (interaction.commandName === "ping") {
    const row = new ActionRowBuilder().addComponents(ButtonBuilder.primary("again", "Relancer"));
    await interaction.reply({ embeds: [new EmbedBuilder().setTitle("Pong !")], components: [row] });
  }
});
await bot.start();
```

## Modales, réponses différées et suivis

```ts
import { ModalBuilder, TextInputBuilder } from "rcord-bot";

bot.onInteraction(async (interaction) => {
  if (interaction.commandName === "ticket") {
    await interaction.showModal(
      new ModalBuilder("ticket:form", "Nouveau ticket")
        .addInput(TextInputBuilder.short("subject", "Sujet").setLength(3, 60))
        .addInput(TextInputBuilder.paragraph("details", "Détails").setRequired(false)),
    );
  } else if (interaction.isModalSubmit && interaction.customId === "ticket:form") {
    await interaction.defer();
    await interaction.editReply(`Ticket « ${interaction.field("subject")} » enregistré.`);
    await interaction.followUp("Un modérateur arrive.", { ephemeral: true });
  } else if (interaction.isAutocomplete) {
    await interaction.autocomplete([{ name: "Help!", value: "help" }]);
  }
});
```

- `interaction.subcommand` donne le chemin des sous-commandes, `interaction.option(name)` lit une option au bout de ce chemin, `interaction.focused` l'option en cours de saisie d'une autocomplétion.
- `defer({ ephemeral })` affiche « réfléchit… » ; `editReply`, `deleteReply`, `followUp`, `editFollowUp` et `deleteFollowUp` restent valables 15 minutes ; `deferUpdate()` accuse un clic sans changer le message.
- `EntitySelectBuilder.users|roles|channels(customId)` crée un menu de membres, de rôles ou de salons ; `EmbedBuilder` gagne `setAuthor`, `setImage`, `setTimestamp` et une icône de pied de page.
- Gestion du serveur : `member`, `addRole`, `removeRole`, `kick`, `ban`, `unban`, `timeout`, `createChannel`, `deleteChannel`, `setPermission`, `createThread`, `react`, `bulkDelete`.

## Voix

```ts
import { OPUS_SILENCE } from "rcord-bot";

const session = await bot.joinVoice(guildId, voiceChannelId);
await session.play(packets);
session.close();
bot.leaveVoice(guildId);
```

- `joinVoice` envoie l'opcode 4, attend `VOICE_SERVER_UPDATE` (ou rejette sur `VOICE_STATE_REFUSED`) puis ouvre `/api/v1/voice/bot` avec le ticket.
- Chaque paquet est un paquet Opus d'exactement 20 ms (1 276 octets au plus) déjà encodé ; `play` les cadence à 50 par seconde, `send` en pousse un seul, `isBotOpusPacket` vérifie la forme comme le serveur. `OPUS_SILENCE` est une trame de silence.
- Le robot doit avoir `VIEW_CHANNEL`, `CONNECT` et `SPEAK` ; il n'entend jamais le salon.

## Comportement

- Fermetures `4009`, `4010`, `4008`, coupure réseau : reprise de session après une attente exponentielle (0,5 à 60 s, avec gigue). `4013` : attente du `retry_after` annoncé puis `Identify`. `4014` ou jeton refusé (`Invalid Session` après `Identify`) : `onFatal`, sans nouvel essai.
- REST : 429 réessayé (trois fois) selon `retry_after` ou `Retry-After` ; toute autre erreur lève `RcordApiError` (`status`, `code`).
- rcord n'accepte `ws://` qu'en boucle locale : depuis une autre machine, utilisez `https://` (le SDK prévient s'il voit `http://` vers une adresse distante).

## Tests

```bash
npm test
npm run test:live
```

`test:live` construit `dist/`, démarre un vrai `rcord-server` (`target/debug/rcord-server`, ou `RCORD_SERVER_BIN`), puis fait tourner les robots d'exemple TypeScript et Python et les extraits de la documentation intégrée : connexion à la gateway, battements, enregistrement de `/ping`, réponse avec embed et boutons, mise à jour au clic, réponse éphémère.
