# rcord-bot (TypeScript)

SDK officiel pour écrire un robot rcord en TypeScript ou JavaScript, typé strictement et **sans aucune dépendance d'exécution** : `fetch` et `WebSocket` natifs. Il couvre toute l'API des robots (J31, J32, J45, J50a) : REST complet avec erreurs typées, gateway robuste, commandes slash et sous-commandes, menus contextuels `USER` et `MESSAGE`, boutons, menus, modales, réponses différées (automatiques si besoin) et suivis, fichiers et `attachment://`, messages privés, surcharges de salon, exclusions et journal d'audit paginé, cache local borné, routeur d'interactions et cogs, voix sur plusieurs serveurs (paquets Opus de 20 ms, fichiers Ogg Opus, pont ffmpeg facultatif). Version 0.5.0 : nouveautés et passage depuis les versions précédentes dans [CHANGELOG.md](CHANGELOG.md).

## Environnement

- Node 22 ou plus (cible officielle, comme le job CI `sdk`) : `fetch`, `FormData`, `Blob` et `WebSocket` globaux ; à partir de 22.18 (ou 23.6), un fichier `.ts` s'exécute tel quel, sinon compilez-le.
- Le paquet n'importe que `node:fs/promises`, `node:path` et `node:url`, pour lire un fichier joint par son chemin ; essayé sous Node 22.23 et 24.12.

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

Composants v2 (0.5) : `ContainerBuilder`, `SectionBuilder`, `TextDisplayBuilder`, `MediaGalleryBuilder`, `FileBuilder`, `SeparatorBuilder` mettent en page un message entier (`IS_COMPONENTS_V2`). `content` et les embeds restent alors vides ; les images et les fichiers accompagnent le message et se citent par `attachment://nom`. 40 composants, 3 niveaux et 4 000 caractères au plus. Exemple exécuté par les tests : « Composants v2 » dans la documentation du portail des développeurs.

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

`reply`, `replyEphemeral`, `update`, `defer({ ephemeral })`, `deferUpdate`, `showModal`, `autocomplete`, `editReply`, `deleteReply`, `followUp`, `editFollowUp`, `deleteFollowUp`, et `respond(...)` qui choisit tout seul (réponse, complément d'une réponse différée ou suivi). Lecture typée : `getString`, `getInteger`, `getNumber`, `getBoolean`, `getUserId`, `getChannelId`, `getRoleId`, `requireString`, `subcommand`, `focused`, `values`, `field(id)`, `requireField(id)`, `fields`.

- Menus contextuels : `ContextMenuCommandBuilder.user("Profil")` ou `.message("Signaler")`, `setDefaultMemberPermissions(bits)` (aussi sur `SlashCommandBuilder`) ; `bot.commands.userCommand(nom, run, options)` et `messageCommand(...)` ; dans le gestionnaire, `targetUser`, `targetMember` (rôles, pseudo, permissions dans le salon) et `targetMessage`. `validateCommands` compte 50 commandes slash et 5 menus de chaque type par portée.
- Échéances : `deadlineMs` vaut 3 000 pour un menu, 5 000 pour une commande slash ; `autoDefer` (option d'une commande, ou `interaction.autoDefer({ ephemeral, marginMs })`) diffère la réponse une seconde avant l'échéance, et `reply`, `replyEphemeral` ou `respond` complètent ensuite le message « réfléchit… ». Passé le délai, `InteractionExpiredError` (`phase: "response"`) est levée avant tout envoi ; les suivis et modifications passent par le jeton, valable 15 minutes (`phase: "token"`, `tokenExpiresAt`). Une horloge se règle par `clock` dans les options du robot.
- Fichiers : `files` sur `reply`, `update`, `followUp`, `editReply`, `editFollowUp`, `bot.sendMessage` et `bot.editMessage` (chemin, `Uint8Array`, `Blob`, flux, `{ source, name, description, spoiler }` ou `AttachmentBuilder`) ; `attachments` (identifiants à garder) lors d'une modification. Une réponse éphémère refuse les fichiers : `EphemeralFilesError` avant l'envoi.

## Applications personnelles

`setIntegrationTypes("guild_install", "user_install")` dit qui installe la commande, `setContexts("guild", "private_channel")` où elle sert. L'application propose aussi l'installation par une personne dans le portail des développeurs, « Installations possibles ». La personne l'installe pour elle et s'en sert partout où elle écrit, sauf dans une conversation secrète.

Le robot n'entre nulle part : il reçoit la commande, et seulement elle. `interaction.isPersonal` vaut alors vrai, `inPrivateChannel` dit si elle vient d'une conversation privée, `guildId` vaut `""` dans ce cas. Pas d'historique, de membres, de noms de salon ou de serveur, de rôles ni de permissions. La réponse publique suit les droits de la personne et porte « Utilisé par » et son nom ; sans « Utiliser des applications externes » dans le salon, elle n'est visible que par elle, et le reçu ne le dit pas. Cinq messages de suivi au plus. `ErrorCodes.PERSONAL_ANSWER_REFUSED` : la réponse n'est pas partie ; la personne sait pourquoi, l'application non.

## OAuth 2.0

`OAuthClient` sert à un site, côté serveur : `start({ scopes })` rend `url`, `state` et `codeVerifier` à garder dans la session de la personne ; `readCallback(adresse, state)` vérifie le retour et rend le code ; `exchangeCode(code, codeVerifier)`, `refresh(jeton)` et `revoke(jeton)` font le reste, `user`, `guilds` et `member` lisent ce que la personne a accepté. `authorizeUrl({ scopes: ["applications.commands"] })` propose d'installer l'application pour soi.

- PKCE en S256 seulement ; une application publique (sans secret) ne peut pas s'en passer.
- Le secret ne sort ni dans une erreur, ni par `JSON.stringify`, ni par `util.inspect`. Ne le mettez jamais dans une page.
- Un jeton de rafraîchissement sert une fois : gardez celui que `refresh` vient de rendre.
- Une page qui ouvre l'accord dans une petite fenêtre ne reçoit rien par `window.opener` : utilisez une redirection ordinaire.

## API REST typée

`bot.api` (`RcordApi`) expose chaque route ouverte aux robots, typée de bout en bout ; `BOT_ROUTES` en donne la liste (68 routes) : messages, réactions, épingles, fils, salons et réglages (`setPermissions`, `deletePermissions`, `setOverwrite`, `syncPermissions`), messages privés (`openDm`, `sendDmMessage`), rôles, membres, modération (`kick`, `ban`, `timeout`, `editMember`, `setNickname`, `moderateVoice`), journal d'audit, webhooks (y compris `executeWebhook`), invitations, commandes. Chaque action accepte `{ reason }`, envoyée dans `X-Audit-Log-Reason` (512 caractères au plus).

Raccourcis du robot : `sendMessage`, `editMessage`, `openDm` et `sendDm` (texte seul), `setPermissions(salon, cible, { allow, deny, type?, reason })` (rôle ou membre déduit), `removePermissions`, `permissionOverwrites`, `timeout(serveur, membre, "10m", { reason })` (10 s à 28 jours, refus local sinon), `untimeout`, `auditLogs(serveur, { user, action, target, before, after, limit, pageSize })` (itérateur asynchrone), `bulkDelete` (2 à 100), `createCategory`, `createVoiceChannel`, `editChannel`, `deleteChannel`, `kick`, `ban`, `unban`, `addRole`, `removeRole`. Aides : `parseDuration`, `formatDuration`, `formatTimestamp(date, "R")`, `permissionNames`.

- Débit : une fenêtre glissante tient d'avance le plafond de 20 requêtes par 10 secondes du robot, en réservant 4 places aux réponses d'interaction (prioritaires) ; un 429 met toute la file en pause le temps annoncé (`retry_after` ou `Retry-After`), sauf un mode lent qui ne concerne que son salon. `rest: { rateLimit, onRateLimit, timeoutMs, maxRetries, maxRetryWaitMs }`.
- Transport : le jeton ne part qu'en `https://` et `wss://`, ou vers la boucle locale (`localhost`, `*.localhost`, `127.0.0.0/8`, `[::1]`) ; une adresse `http://` ou `ws://` vers une autre machine lève une `TypeError` dès la construction du client, sauf `allowInsecure: true` (réseau de test de confiance seulement). Aucune redirection n'est suivie (`redirect: "error"`), le jeton d'un webhook est remplacé par `***` dans `path` et le message des erreurs, et un identifiant qui n'est pas un snowflake décimal ou un segment `.`/`..` lève une `TypeError` avant tout envoi.
- Erreurs : chaque refus devient une sous-classe de `RcordApiError` (`BadRequestError`, `ForbiddenError`, `NotFoundError`, `RateLimitError`, `ServerError`, et par code : `DmNoSharedGuildError`, `DmBlockedError`, `DmClosedError`, `EphemeralFilesError`, `FilesLimitError`, `EmbedAttachmentError`, `OverwriteNotHeldError`, `OverwriteManageRolesError`, `OverwriteRoleAboveError`, `ContextMenuLimitError`, `InteractionAnsweredError`…) avec `status`, `code`, `codeName`, `serverMessage`, `retryAfterMs` et un `message` qui explique le code ; `RcordNetworkError` (`timedOut`) ; lectures et `PUT`/`PATCH`/`DELETE` réessayés sur 502, 503, 504 et coupure réseau, jamais un `POST`.

## Cache

`bot.cache` garde guildes, salons, rôles et membres dans des LRU bornées (`cache: { maxGuilds, maxChannels, maxRoles, maxMembers, memberTtlMs }`, `cache: false` pour le couper), tenues par `READY`, `GUILD_*`, `CHANNEL_*`, `GUILD_ROLE_*`, `GUILD_MEMBER_*` et `GUILD_BAN_ADD`, vidées à chaque `READY`. `guild`, `channel`, `guildChannels`, `guildRoles`, `role`, `member` relisent le REST quand l'objet manque ; `memberPermissions(guildId, userId)` calcule les permissions de serveur d'un membre, `memberChannelPermissions(channelId, userId)` celles d'un salon (surcharges de la catégorie puis du salon, comme le serveur) ; `voiceState`, `voiceChannelOf` et `voiceMembers` suivent les salons vocaux (intent `GUILD_VOICE_STATES`). Un membre en cache n'est tenu pour sûr qu'avec l'intent `GUILD_MEMBERS`, sinon 60 secondes.

## Gateway et événements

`bot.on("MESSAGE_CREATE", (message) => …)` est typé par `GatewayEvents` ; `once`, `off`, `waitFor(event, predicate, timeoutMs)`. `setPresence({ status, activities, custom_status, activities_in_guilds })` envoie l'opcode 3, renvoyé de lui-même après `READY` et `RESUMED`. Battement au rythme de `Hello`, connexion zombie détectée, `Resume` après `4009`, `4010`, `4008`, `Reconnect` ou coupure, attente exponentielle de 0,5 à 60 s avec gigue, `retry_after` de `4013` respecté, arrêt sur `4014` ou jeton refusé (`onFatal`). `bot.latencyMs` donne la latence du battement.

### Plusieurs connexions (0.5)

`new AutoShardedClient({ token, baseUrl })` remplace `RcordBot` pour un robot présent sur beaucoup de serveurs : il demande à l'instance le nombre de parts, les démarre à sa cadence et range chaque serveur sur la sienne. `new ShardedBotClient({ token, baseUrl, shardCount: 4, shardIds: [0, 1] })` n'ouvre que les parts demandées, pour répartir un robot entre plusieurs programmes. `SHARD_READY`, `SHARD_RESUMED`, `SHARD_DISCONNECT` et `SHARD_ERROR` suivent chaque part ; `READY` arrive une fois, quand toutes sont prêtes. `bot.shards`, `bot.latencies` et `bot.shardOf(guildId)` donnent l'état. Une part en échec n'arrête pas les autres ; un jeton révoqué arrête tout et le dit une fois (`onFatal`).

## Voix

```ts
import { createReadStream } from "node:fs";
import { oggOpusPackets } from "rcord-bot";

const connection = await bot.joinVoice(guildId, channelId);
connection.on("disconnect", (info) => console.log(info.reason));
const result = await connection.play(oggOpusPackets(createReadStream("musique.opus")));
connection.disconnect();
```

- `play` cadence 50 paquets par seconde et refuse un paquet qui ne fait pas exactement 20 ms (`VoiceError`, `strict: false` pour l'ignorer) ; pendant une reconnexion, la lecture se met en pause puis reprend où elle en était (`whileReconnecting: "drop"` pour l'ancien comportement, `interruptions` dans le résultat) ; `stop()` ou `signal` l'interrompent même si la source est bloquée ; `setMute`, `setDeaf`, `move(channelId)`.
- Reconnexion : après une coupure de la connexion audio, d'un déplacement par un modérateur (nouveau ticket suivi, événement `move`) ou d'une reprise du gateway, la connexion redemande un ticket (3 essais par minute). Refus définitifs (40087, 40088, 40032, 40035, 40004) : `disconnect` avec `reason: "refused"`. Retrait par un modérateur, vu par `VOICE_STATE_UPDATE` (intent `GUILD_VOICE_STATES`) : `reason: "removed"`, sans nouvel essai.
- Sources : `oggOpusPackets` lit un fichier ou un flux Ogg Opus (pages à cheval, contrôle CRC, `OpusHead` et `OpusTags` sautés) ; `silence(n)` ; `encodeOggOpus` écrit un fichier ; `sineWave()` génère du PCM 48 kHz ; `ffmpegOpus(spawn, source)` transcode un fichier quelconque ou ce PCM en Opus 20 ms si ffmpeg est installé (`import { spawn } from "node:child_process"`). ffmpeg n'ouvre alors que des fichiers locaux, ou que `http` et `https` quand la source est une adresse web ; l'option `protocols` choisit une autre liste. Une adresse donnée par un membre peut encore viser votre propre réseau : vérifiez son hôte avant de la jouer. Encodez vos propres fichiers avec `ffmpeg -i musique.mp3 -c:a libopus -frame_duration 20 musique.opus`.
- Une `VoiceConnection` par serveur (`bot.voiceConnection(guildId)`, `bot.voiceConnections`) : rejoindre un salon d'un autre serveur ne ferme plus la première, et la connexion d'un serveur se ferme seule (`reason: "guild_left"`) quand le robot le quitte ou en est retiré. Un robot n'entend jamais le salon.

## Contrôles

```bash
npm run check   # tsc --strict sur src, examples et tests
npm run build   # paquet dist sans types Node
npm test        # tests unitaires (dont tests/j50b.test.ts et tests/j66b.test.ts)
npm run test:live   # vrais rcord-server et rcord-voice (cargo build -p rcord-server -p rcord-voice) : live.test.ts, j50b.live.test.ts et j66b.live.test.ts
```

`RCORD_LIVE_ONLY="community"` ne lance que les sous-tests dont le nom correspond ; `RCORD_SERVER_BIN`, `RCORD_VOICE_BIN` et `RCORD_PYTHON` choisissent les exécutables.
