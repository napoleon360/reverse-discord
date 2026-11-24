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
