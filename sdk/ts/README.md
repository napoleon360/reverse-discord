# rcord-bot (TypeScript)

SDK officiel pour écrire un robot rcord en TypeScript ou JavaScript, typé strictement et **sans aucune dépendance d'exécution** : `fetch` et `WebSocket` natifs. Il couvre toute l'API des robots (J31, J32, J45) : REST complet, gateway robuste, commandes slash et sous-commandes, boutons, menus, modales, réponses différées et suivis, cache local borné, routeur d'interactions et cogs, voix (paquets Opus de 20 ms, fichiers Ogg Opus, pont ffmpeg facultatif).

## Environnement

- Node 22.18 ou plus (ou 23.6) : `fetch`, `WebSocket` globaux, et un fichier `.ts` s'exécute tel quel.
- Node 20.3 à 22.17 (jamais essayé) : lancer avec `--experimental-websocket` et compiler le `.ts`, ou passer `createSocket: (url) => new MaWebSocket(url)`.
- Le cœur du paquet n'importe aucun module `node:` (`npm run build` le compile sans les types de Node) ; il n'a été essayé que sous Node 24.

## Installation

```bash
cd chemin/vers/rcord/sdk/ts && npm install && npm run build
cd mon-robot && npm install chemin/vers/rcord/sdk/ts
```

## Démarrage

```ts
import { ActionRowBuilder, ButtonBuilder, EmbedBuilder, RcordBot, SlashCommandBuilder } from "rcord-bot";

const bot = new RcordBot({ token: process.env.RCORD_BOT_TOKEN ?? "", baseUrl: "https://pi.local", syncCommands: true });

bot.commands.command({
  data: new SlashCommandBuilder().setName("ping").setDescription("Mesure la latence"),
  run: (interaction) =>
    interaction.reply({
      embeds: [new EmbedBuilder().setTitle("Pong !").setColor(0x5865f2)],
      components: [new ActionRowBuilder(ButtonBuilder.primary("ping:again", "Relancer"))],
    }),
});
bot.commands.button("ping:again", (interaction) => interaction.replyEphemeral("Encore là !"));

await bot.start();
```

`syncCommands: true` enregistre au premier `READY` toutes les commandes du routeur (et de tous les cogs) en un seul `PUT` par portée.

## Exemples

- `examples/starter-bot.ts` : `/ping` (embed, latence, boutons), `/ticket` (modale, réponse différée, suivi éphémère), `/radio` (une seconde de silence Opus).
- `examples/community-bot.ts` : robot communautaire complet façon DraftBot, en six cogs : accueil (`GUILD_MEMBER_ADD`), utilitaires (`/ping`, `/serveur` avec délai), modération (`/mod avertir|exclure|expulser|purge` avec contrôle des permissions par le cache), tickets et candidatures (panneau à boutons, modales, salon privé créé avec ses réglages, fermeture), menu de rôles, radio (`/radio jouer|stop|quitter`, autocomplétion, lecture de `examples/assets/melody.opus`).

```bash
RCORD_URL="https://pi.local" RCORD_BOT_TOKEN="votre-jeton" node examples/community-bot.ts
```

## Builders

`EmbedBuilder`, `ButtonBuilder`, `SelectMenuBuilder`, `EntitySelectBuilder`, `ActionRowBuilder`, `ModalBuilder`, `TextInputBuilder`, `SlashCommandBuilder` (avec `addSubcommand`, `addSubcommandGroup`, `addStringOption`, `addIntegerOption`, `addNumberOption`, `addBooleanOption`, `addUserOption`, `addChannelOption`, `addRoleOption`, `addMentionableOption`). Chaque setter valide localement les règles du serveur et lève `BuilderError` (une `RangeError`) avant tout envoi : longueurs (titre 256, description 4 096, 25 champs de 256 et 1 024, 6 000 caractères et 10 embeds par message), liens `https://` ou médias `/api/v1/…`, 5 rangées de 5 boutons ou un menu seul, `custom_id` uniques, menus de 1 à 25 options aux valeurs distinctes, modales de 1 à 5 champs, noms de commande `a-z0-9_-`, options obligatoires d'abord, choix du bon type, `choices` exclusif de `autocomplete`, sous-commandes sans options ordinaires mêlées, 16 384 octets d'options. `commandProblem(spec)` et `validateCommands(specs)` rendent le même diagnostic que le serveur.

## Routeur et cogs

```ts
import { ModalBuilder, RcordBot, SlashCommandBuilder, TextInputBuilder, listen } from "rcord-bot";
import type { Cog, Interaction } from "rcord-bot";

class TicketsCog implements Cog<RcordBot> {
  readonly name = "tickets";
  readonly commands = [
    {
      data: new SlashCommandBuilder().setName("ticket").setDescription("Ouvre un ticket"),
      run: (interaction: Interaction) =>
        interaction.showModal(new ModalBuilder("ticket:form", "Nouveau ticket").addInputs(TextInputBuilder.short("sujet", "Sujet"))),
      cooldownMs: 10_000,
    },
  ];
  readonly modals = [
    { prefix: "ticket:form", run: (interaction: Interaction) => interaction.replyEphemeral(`Ticket « ${interaction.requireField("sujet")} » reçu.`) },
  ];
  readonly events = [listen<RcordBot, "GUILD_MEMBER_ADD">("GUILD_MEMBER_ADD", (member) => console.log(`arrivée de ${member.user.username}`))];
}

const bot = new RcordBot({ token: process.env.RCORD_BOT_TOKEN ?? "", baseUrl: "https://pi.local", syncCommands: true });
await bot.addCog(new TicketsCog());
await bot.start();
```

`removeCog(name)` retire ses commandes, routes et écouteurs ; un `addCog` qui échoue (préfixe déjà pris, `load` qui lève) ne laisse rien derrière lui.

- Commandes slash par nom, sous-commandes par chemin (`subcommands: { "ouvrir": …, "role donner": … }`), autocomplétion (`autocomplete` : une fonction ou une par option).
- Boutons, menus et modales par préfixe de `custom_id` ; le préfixe le plus long gagne (`ticket:` et `ticket:close:` coexistent). `interaction.customIdParts` découpe sur `:`.
- `cooldownMs` par commande et par membre (message éphémère), message d'erreur éphémère automatique si un gestionnaire lève (`bot.commands.onError`), textes surchargeables (`router: { failure, cooldown }`).
- Une interaction non routée arrive à `bot.onInteraction(...)` comme avant.

## Interactions

`reply`, `replyEphemeral`, `update`, `defer({ ephemeral })`, `deferUpdate`, `showModal`, `autocomplete`, `editReply`, `deleteReply`, `followUp`, `editFollowUp`, `deleteFollowUp`, et `respond(...)` qui choisit tout seul (réponse, complément d'une réponse différée ou suivi). Lecture typée : `getString`, `getInteger`, `getNumber`, `getBoolean`, `getUserId`, `getChannelId`, `getRoleId`, `requireString`, `subcommand`, `focused`, `values`, `field(id)`, `requireField(id)`, `fields`. Une réponse d'interaction doit partir dans les 5 secondes : un gestionnaire qui lit d'abord le REST commence par `defer()`.

## API REST typée

`bot.api` (`RcordApi`) expose chaque route ouverte aux robots, typée de bout en bout ; `BOT_ROUTES` en donne la liste (64 routes) : messages, réactions, épingles, fils, salons et réglages (`setOverwrite`, `syncPermissions`), rôles, membres, modération (`kick`, `ban`, `timeout`, `editMember`, `setNickname`, `moderateVoice`), journal d'audit, webhooks (y compris `executeWebhook`), invitations, commandes. Les raccourcis historiques (`bot.sendMessage`, `bot.addRole`, `bot.kick`…) restent disponibles.

- Débit : une fenêtre glissante tient d'avance le plafond de 20 requêtes par 10 secondes du robot, en réservant 4 places aux réponses d'interaction (prioritaires) ; un 429 met toute la file en pause le temps annoncé (`retry_after` ou `Retry-After`), sauf un mode lent qui ne concerne que son salon. `rest: { rateLimit, onRateLimit, timeoutMs, maxRetries, maxRetryWaitMs }`.
- Transport : le jeton ne part qu'en `https://` et `wss://`, ou vers la boucle locale (`localhost`, `*.localhost`, `127.0.0.0/8`, `[::1]`) ; une adresse `http://` ou `ws://` vers une autre machine lève une `TypeError` dès la construction du client, sauf `allowInsecure: true` (réseau de test de confiance seulement). Aucune redirection n'est suivie (`redirect: "error"`), le jeton d'un webhook est remplacé par `***` dans `path` et le message des erreurs, et un identifiant qui n'est pas un snowflake décimal ou un segment `.`/`..` lève une `TypeError` avant tout envoi.
- Erreurs : `RcordApiError` (`status`, `code`, `retryAfterMs`, `isRateLimit`, `isNotFound`, `isForbidden`), `RcordNetworkError` (`timedOut`) ; lectures et `PUT`/`PATCH`/`DELETE` réessayés sur 502, 503, 504 et coupure réseau, jamais un `POST`.

## Cache

`bot.cache` garde guildes, salons, rôles et membres dans des LRU bornées (`cache: { maxGuilds, maxChannels, maxRoles, maxMembers, memberTtlMs }`, `cache: false` pour le couper), tenues par `READY`, `GUILD_*`, `CHANNEL_*`, `GUILD_ROLE_*`, `GUILD_MEMBER_*` et `GUILD_BAN_ADD`, vidées à chaque `READY`. `guild`, `channel`, `guildChannels`, `guildRoles`, `role`, `member` relisent le REST quand l'objet manque ; `memberPermissions(guildId, userId)` calcule les permissions de serveur d'un membre. Un membre en cache n'est tenu pour sûr qu'avec l'intent `GUILD_MEMBERS`, sinon 60 secondes.

## Gateway et événements

`bot.on("MESSAGE_CREATE", (message) => …)` est typé par `GatewayEvents` ; `once`, `off`, `waitFor(event, predicate, timeoutMs)`. `setPresence({ status, activities, custom_status, activities_in_guilds })` envoie l'opcode 3, renvoyé de lui-même après `READY` et `RESUMED`. Battement au rythme de `Hello`, connexion zombie détectée, `Resume` après `4009`, `4010`, `4008`, `Reconnect` ou coupure, attente exponentielle de 0,5 à 60 s avec gigue, `retry_after` de `4013` respecté, arrêt sur `4014` ou jeton refusé (`onFatal`). `bot.latencyMs` donne la latence du battement.

## Voix

```ts
import { createReadStream } from "node:fs";
import { oggOpusPackets } from "rcord-bot";

const connection = await bot.joinVoice(guildId, channelId);
connection.on("disconnect", (info) => console.log(info.reason));
const result = await connection.play(oggOpusPackets(createReadStream("musique.opus")));
connection.disconnect();
```

- `play` cadence 50 paquets par seconde et refuse un paquet qui ne fait pas exactement 20 ms (`VoiceError`, `strict: false` pour l'ignorer) ; `stop()` l'interrompt ; `setMute`, `setDeaf`, `move(channelId)`.
- Reconnexion : après une coupure de la connexion audio, d'un déplacement par un modérateur (nouveau ticket suivi, événement `move`) ou d'une reprise du gateway, la connexion redemande un ticket (3 essais par minute). Refus définitifs (40087, 40088, 40032, 40035, 40004) : `disconnect` avec `reason: "refused"`. Retrait par un modérateur, vu par `VOICE_STATE_UPDATE` (intent `GUILD_VOICE_STATES`) : `reason: "removed"`, sans nouvel essai.
- Sources : `oggOpusPackets` lit un fichier ou un flux Ogg Opus (pages à cheval, contrôle CRC, `OpusHead` et `OpusTags` sautés) ; `silence(n)` ; `encodeOggOpus` écrit un fichier ; `sineWave()` génère du PCM 48 kHz ; `ffmpegOpus(spawn, source)` transcode un fichier quelconque ou ce PCM en Opus 20 ms si ffmpeg est installé (`import { spawn } from "node:child_process"`). Encodez vos propres fichiers avec `ffmpeg -i musique.mp3 -c:a libopus -frame_duration 20 musique.opus`.
- Un robot n'entend jamais le salon et n'occupe qu'un salon vocal sur l'instance : rejoindre une autre guilde ferme la connexion précédente.

## Contrôles

```bash
npm run check   # tsc --strict sur src, examples et tests
npm run build   # paquet dist sans types Node
npm test        # tests unitaires
npm run test:live   # vrais rcord-server et rcord-voice (cargo build -p rcord-server -p rcord-voice)
```

`RCORD_LIVE_ONLY="community"` ne lance que les sous-tests dont le nom correspond ; `RCORD_SERVER_BIN`, `RCORD_VOICE_BIN` et `RCORD_PYTHON` choisissent les exécutables.
