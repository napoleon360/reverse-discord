import assert from "node:assert/strict";
import type { ChildProcess } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer as httpServer } from "node:http";
import type { IncomingMessage, Server, ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { join } from "node:path";
import test from "node:test";
import type { TestContext } from "node:test";
import { sdkExample } from "../../../apps/desktop/ui/src/lib/devDocs.ts";
import * as sdk from "../src/index.ts";
import { Permissions } from "../src/index.ts";
import {
  COMMUNITY_INTENTS,
  COMMUNITY_PERMISSIONS,
  Harness,
  SWEEP_PERMISSIONS,
  followsMelody,
  lines,
  listenRelay,
  melody,
  melodyFile,
  python,
  repoRoot,
  sdkRoot,
  skipped,
  sleep,
  until,
} from "./harness.ts";
import type { Account, App, Guild, Json } from "./harness.ts";

type StationMode = "full" | "cut-once" | "cut-forever" | "stall";

function pageBoundary(bytes: Uint8Array, fraction: number): number {
  for (let index = Math.floor(bytes.length * fraction); index + 4 <= bytes.length; index += 1) {
    if (bytes[index] === 0x4f && bytes[index + 1] === 0x67 && bytes[index + 2] === 0x67 && bytes[index + 3] === 0x53) {
      return index;
    }
  }
  return bytes.length;
}

class Station {
  readonly bytes = new Uint8Array(readFileSync(melodyFile));
  readonly cut = pageBoundary(this.bytes, 0.4);
  readonly server: Server;
  mode: StationMode = "full";
  requests = 0;
  #held: ServerResponse[] = [];

  constructor() {
    this.server = httpServer((request: IncomingMessage, response: ServerResponse) => this.#serve(request, response));
  }

  async start(): Promise<string> {
    await new Promise<void>((done) => this.server.listen(0, "127.0.0.1", () => done()));
    const address = this.server.address() as AddressInfo;
    return `http://127.0.0.1:${address.port}/direct.opus`;
  }

  #serve(request: IncomingMessage, response: ServerResponse): void {
    this.requests += 1;
    if (request.url !== "/direct.opus") {
      response.writeHead(404).end();
      return;
    }
    const first = this.requests === 1;
    if (this.mode === "cut-forever" && !first) {
      response.writeHead(503).end();
      return;
    }
    response.writeHead(200, { "Content-Type": "audio/ogg", "Content-Length": String(this.bytes.length) });
    if (this.mode === "full" || (this.mode === "cut-once" && !first)) {
      response.end(Buffer.from(this.bytes));
      return;
    }
    response.write(Buffer.from(this.bytes.subarray(0, this.cut)));
    if (this.mode === "stall") {
      this.#held.push(response);
      return;
    }
    setTimeout(() => response.socket?.end(), 50);
  }

  reset(mode: StationMode): void {
    this.mode = mode;
    this.requests = 0;
    for (const held of this.#held) {
      held.destroy();
    }
    this.#held = [];
  }

  async stop(): Promise<void> {
    this.reset("full");
    this.server.closeAllConnections();
    await new Promise<void>((done) => this.server.close(() => done()));
  }
}

type Bot = { label: string; process: ChildProcess; commands: Map<string, string> };

async function launch(harness: Harness, app: App, owner: Account, guild: Guild, label: string, commandLine: string, args: string[], env: Record<string, string> = {}): Promise<Bot> {
  const process = harness.launch(label, commandLine, args, { RCORD_BOT_TOKEN: app.token, RCORD_URL: harness.base, ...env });
  await until(`${label} online`, async () => (lines(harness, label).includes("prêt") ? true : null), 40_000);
  const commands = await until(`${label} commands`, async () => {
    const listed = (await harness.ok("GET", `/guilds/${guild.id}/commands`, owner.auth)) as Json[];
    const mine = listed.filter((entry) => entry.application_id === app.id);
    return mine.length > 0 ? new Map(mine.map((entry) => [entry.name as string, entry.id as string])) : null;
  });
  return { label, process, commands };
}

function ask(harness: Harness, bot: Bot, account: Account, channelId: string, name: string, options: Json[]): Promise<Json> {
  return harness.interact(account, { type: "command", channel_id: channelId, command_id: bot.commands.get(name), options });
}

function sub(name: string, options: Array<[string, unknown]>): Json[] {
  return [{ name, options: options.map(([key, value]) => ({ name: key, value })) }];
}

async function ephemeral(account: Account, accepted: Json, timeoutMs = 10_000): Promise<Json> {
  const created = await account.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id && message.app?.ephemeral === true, timeoutMs);
  if (created.app?.interaction?.deferred !== true) {
    return created;
  }
  const completed = await account.watcher.next("MESSAGE_UPDATE", (message) => message.id === created.id, timeoutMs);
  return { ...created, ...completed };
}

async function publicReply(account: Account, accepted: Json, timeoutMs = 15_000): Promise<Json> {
  const created = await account.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id && message.app?.ephemeral !== true, timeoutMs);
  if (created.app?.interaction?.deferred !== true) {
    return created;
  }
  const completed = await account.watcher.next("MESSAGE_UPDATE", (message) => message.id === created.id, timeoutMs);
  return { ...created, ...completed, channel_id: created.channel_id };
}

async function noPublicReply(account: Account, accepted: Json): Promise<void> {
  await sleep(800);
  await assert.rejects(
    account.watcher.seek("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id && message.app?.ephemeral !== true, 200),
    "the refusal stays between the bot and the member",
  );
}

async function role(harness: Harness, owner: Account, guildId: string, name: string, permissions: number, position: number): Promise<string> {
  const created = await harness.ok("POST", `/guilds/${guildId}/roles`, owner.auth, { name, permissions });
  await harness.ok("PATCH", `/guilds/${guildId}/roles/${created.id as string}`, owner.auth, { position });
  return created.id as string;
}

async function grant(harness: Harness, owner: Account, guildId: string, member: Account, roleId: string): Promise<void> {
  await harness.ok("PUT", `/guilds/${guildId}/members/${member.id}/roles/${roleId}`, owner.auth, {});
}

async function auditReason(harness: Harness, owner: Account, guildId: string, action: string, targetId: string | null): Promise<string | null> {
  const query = targetId === null ? `action_type=${action}` : `action_type=${action}&target_id=${targetId}`;
  const page = await harness.ok("GET", `/guilds/${guildId}/audit-logs?${query}`, owner.auth);
  const entry = (page.entries as Json[])[0];
  assert.ok(entry !== undefined, `an audit entry ${action} exists`);
  return (entry.reason as string | null) ?? null;
}

function excludeOptions(target: string, duration: string, reason?: string): Json[] {
  return sub("exclure", [["membre", target], ["duree", duration], ...(reason === undefined ? [] : ([["raison", reason]] as Array<[string, unknown]>))]);
}

function checker(t: TestContext, harness: Harness, label: string): (name: string, body: () => Promise<void>) => Promise<void> {
  return (name, body) =>
    t.test(name, async () => {
      try {
        await body();
      } catch (error) {
        console.error(lines(harness, label));
        console.error(lines(harness, "server"));
        throw error;
      }
    });
}

async function moderationFixes(t: TestContext, harness: Harness, flavour: string, commandLine: string, args: string[]): Promise<void> {
  const tag = flavour.toLowerCase();
  const owner = await harness.register(`modchef_${tag}`);
  const modo = await harness.register(`modo_${tag}`);
  const veteran = await harness.register(`veteran_${tag}`);
  const cible = await harness.register(`cible_${tag}`);
  const haut = await harness.register(`haut_${tag}`);
  const alice = await harness.register(`simple_${tag}`);
  const partant = await harness.register(`partant_${tag}`);
  const guild = await harness.guild(owner, `Modération ${flavour}`);
  for (const member of [modo, veteran, cible, haut, alice, partant]) {
    await harness.join(owner, guild.id, member);
  }
  const app = await harness.application(owner, guild.id, `Modération ${flavour}`, COMMUNITY_PERMISSIONS, COMMUNITY_INTENTS);
  await harness.ok("PATCH", `/guilds/${guild.id}/roles/${app.roleId}`, owner.auth, { position: 10 });
  const modRole = await role(harness, owner, guild.id, "Modérateurs", Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS | Permissions.MANAGE_MESSAGES, 3);
  const vetRole = await role(harness, owner, guild.id, "Vétérans", 0, 6);
  const highRole = await role(harness, owner, guild.id, "Fondateurs", 0, 12);
  await grant(harness, owner, guild.id, modo, modRole);
  await grant(harness, owner, guild.id, veteran, vetRole);
  await grant(harness, owner, guild.id, haut, highRole);
  const label = `moderation-${tag}`;
  const bot = await launch(harness, app, owner, guild, label, commandLine, args);
  const check = checker(t, harness, label);
  try {
    await check(`${flavour} M1: a refusal stays ephemeral`, async () => {
      const accepted = await ask(harness, bot, alice, guild.text, "mod", sub("avertir", [["membre", cible.id], ["raison", "Spam"]]));
      const refusal = await ephemeral(alice, accepted);
      assert.equal(refusal.content, "Vous n'avez pas la permission nécessaire pour cette commande.");
      await noPublicReply(alice, accepted);
    });
    await check(`${flavour} M2: a moderator cannot time out a member ranked above them`, async () => {
      const accepted = await ask(harness, bot, modo, guild.text, "mod", excludeOptions(veteran.id, "10m"));
      const refusal = await ephemeral(modo, accepted);
      assert.equal(refusal.content, `Vous ne pouvez pas modérer <@${veteran.id}> : son rôle le plus haut est égal ou supérieur au vôtre.`);
      await noPublicReply(modo, accepted);
      const member = await harness.ok("GET", `/guilds/${guild.id}/members/${veteran.id}`, owner.auth);
      assert.equal(member.timed_out_until ?? null, null, "the veteran was not timed out");
    });
    await check(`${flavour} M3: free durations, one day reads as one day, invalid ones are refused`, async () => {
      const invalid = await ask(harness, bot, owner, guild.text, "mod", excludeOptions(cible.id, "3 ans"));
      assert.equal((await ephemeral(owner, invalid)).content, "Durée invalide : « 3 ans ». Utilisez par exemple 10s, 5m, 2h ou 7d, entre 10 secondes et 28 jours.");
      const tooLong = await ask(harness, bot, owner, guild.text, "mod", excludeOptions(cible.id, "29d"));
      assert.equal((await ephemeral(owner, tooLong)).content, "Durée invalide : « 29d ». Utilisez par exemple 10s, 5m, 2h ou 7d, entre 10 secondes et 28 jours.");
      const short = await ask(harness, bot, owner, guild.text, "mod", excludeOptions(partant.id, "1h30m"));
      assert.equal((await publicReply(owner, short)).content, `<@${partant.id}> est exclu pour 1 h 30 min.`);
      const accepted = await ask(harness, bot, owner, guild.text, "mod", excludeOptions(cible.id, "1d"));
      const answer = await publicReply(owner, accepted);
      assert.equal(answer.content, `<@${cible.id}> est exclu pour 1 j.`);
      const member = await harness.ok("GET", `/guilds/${guild.id}/members/${cible.id}`, owner.auth);
      assert.ok(Math.abs((member.timed_out_until as number) - (Date.now() / 1000 + 86_400)) < 120, JSON.stringify(member));
    });
    await check(`${flavour} M4: the moderator and the reason reach the audit log`, async () => {
      assert.equal(await auditReason(harness, owner, guild.id, "member_timeout", cible.id), `Exclusion (par ${owner.name})`);
      const reasoned = await ask(harness, bot, owner, guild.text, "mod", excludeOptions(cible.id, "5m", "Spam répété"));
      await publicReply(owner, reasoned);
      assert.equal(await auditReason(harness, owner, guild.id, "member_timeout", cible.id), `Spam répété (par ${owner.name})`);
      for (const text of ["un", "deux"]) {
        await harness.ok("POST", `/channels/${guild.text}/messages`, owner.auth, { content: text });
      }
      const purging = await ask(harness, bot, owner, guild.text, "mod", sub("purge", [["nombre", 2]]));
      assert.equal((await ephemeral(owner, purging, 15_000)).content, "2 message(s) supprimé(s).");
      assert.equal(await auditReason(harness, owner, guild.id, "message_bulk_delete", null), `Purge (par ${owner.name})`);
      const kicking = await ask(harness, bot, owner, guild.text, "mod", sub("expulser", [["membre", partant.id], ["raison", "Spam répété"]]));
      await publicReply(owner, kicking);
      assert.equal(await auditReason(harness, owner, guild.id, "member_kick", partant.id), `Spam répété (par ${owner.name})`);
    });
    await check(`${flavour} M5: a purge honours a channel overwrite that denies Manage Messages`, async () => {
      await harness.ok("PUT", `/channels/${guild.text}/permissions/${modRole}`, owner.auth, { type: 0, allow: 0, deny: Permissions.MANAGE_MESSAGES });
      for (const text of ["trois", "quatre"]) {
        await harness.ok("POST", `/channels/${guild.text}/messages`, owner.auth, { content: text });
      }
      try {
        const accepted = await ask(harness, bot, modo, guild.text, "mod", sub("purge", [["nombre", 2]]));
        const refusal = await ephemeral(modo, accepted);
        assert.equal(refusal.content, "Vous n'avez pas la permission nécessaire pour cette commande.");
        const history = (await harness.ok("GET", `/channels/${guild.text}/messages?limit=2`, owner.auth)) as Json[];
        assert.deepEqual(history.map((message) => message.content).sort(), ["quatre", "trois"]);
      } finally {
        await harness.api("DELETE", `/channels/${guild.text}/permissions/${modRole}`, owner.auth);
      }
    });
    await check(`${flavour} M6: a member above the bot gets an ephemeral explanation`, async () => {
      const accepted = await ask(harness, bot, owner, guild.text, "mod", sub("expulser", [["membre", haut.id]]));
      const refusal = await ephemeral(owner, accepted);
      assert.equal(refusal.content, `<@${haut.id}> est hors de portée du robot : son rôle est au-dessus de celui du robot.`);
      await noPublicReply(owner, accepted);
      const member = await harness.api("GET", `/guilds/${guild.id}/members/${haut.id}`, owner.auth);
      assert.equal(member.status, 200, "the member is still there");
    });
  } finally {
    await harness.stopChild(bot.process);
    await sleep(500);
  }
}

const FINISHED = /^(Lecture (terminée|arrêtée|interrompue)|Flux coupé|Piste terminée)/;

function finalMessage(account: Account, accepted: Json, prefix: RegExp, timeoutMs = 30_000): Promise<Json> {
  return account.watcher.seek("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id && prefix.test(String(message.content)), timeoutMs);
}

async function radioFixes(t: TestContext, harness: Harness, flavour: string, commandLine: string, args: string[]): Promise<void> {
  const tag = flavour.toLowerCase();
  const owner = await harness.register(`radiochef_${tag}`);
  const second = await harness.register(`radioami_${tag}`);
  const first = await harness.guild(owner, `Radio ${flavour}`);
  const other = await harness.guild(owner, `Radio bis ${flavour}`);
  await harness.join(owner, other.id, second);
  const lounge = await harness.ok("POST", `/guilds/${first.id}/channels`, owner.auth, { name: "Salon 2", kind: "voice" });
  const permissions = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK;
  const app = await harness.application(owner, first.id, `Radio ${flavour}`, permissions, COMMUNITY_INTENTS);
  await harness.ok("POST", `/applications/${app.id}/install`, owner.auth, { guild_id: other.id, permissions });
  const station = new Station();
  const url = await station.start();
  const label = `radio-${tag}`;
  const bot = await launch(harness, app, owner, first, label, commandLine, args, { RCORD_RADIO_STATIONS: `direct=${url}` });
  const check = checker(t, harness, label);
  const play = (account: Account, guild: Guild, options: Array<[string, unknown]>): Promise<Json> => ask(harness, bot, account, guild.text, "radio", sub("jouer", options));
  try {
    await check(`${flavour} R1: a text channel or no voice channel gets a clear refusal`, async () => {
      const accepted = await play(owner, first, [["salon", first.text]]);
      const refusal = await ephemeral(owner, accepted);
      assert.equal(refusal.content, `<#${first.text}> n'est pas un salon vocal.`);
      await noPublicReply(owner, accepted);
      const nowhere = await play(owner, first, []);
      assert.equal((await ephemeral(owner, nowhere)).content, "Rejoignez un salon vocal ou indiquez-en un avec l'option salon.");
      await noPublicReply(owner, nowhere);
    });
    await check(`${flavour} R2: an unknown station is refused`, async () => {
      const accepted = await play(owner, first, [["salon", first.voice], ["station", "inconnue"]]);
      const refusal = await ephemeral(owner, accepted);
      assert.equal(refusal.content, "Station introuvable : « inconnue ». Stations disponibles : melodie, silence, direct.");
      await noPublicReply(owner, accepted);
    });
    await harness.ok("POST", "/voice/join", owner.auth, { guild_id: first.id, channel_id: first.voice });
    const { relay, heard } = await listenRelay(harness, owner);
    try {
      await check(`${flavour} R3: a cut stream resumes where it stopped`, async () => {
        heard.length = 0;
        station.reset("cut-once");
        const accepted = await play(owner, first, [["station", "direct"]]);
        const done = await finalMessage(owner, accepted, FINISHED);
        assert.equal(done.content, "Lecture terminée : « direct », 101 trame(s), 1 coupure(s) du flux rattrapée(s).");
        assert.equal(station.requests, 2);
        await until("the whole melody over the relay", async () => (heard.length >= melody.length - 5 ? true : null), 10_000);
        assert.equal(followsMelody(heard), heard.length);
      });
      await check(`${flavour} R4: a second channel of the same server is refused while the radio plays`, async () => {
        const playing = await play(owner, first, [["salon", first.voice], ["station", "melodie"]]);
        await publicReply(owner, playing);
        const accepted = await play(owner, first, [["salon", lounge.id as string], ["station", "melodie"]]);
        const refusal = await ephemeral(owner, accepted);
        assert.equal(refusal.content, `La radio joue déjà « melodie » dans <#${first.voice}>. Utilisez /radio stop pour l'arrêter.`);
        const done = await finalMessage(owner, playing, FINISHED);
        assert.equal(done.content, "Lecture terminée : « melodie », 101 trame(s).");
      });
      await check(`${flavour} R5: two servers play at the same time`, async () => {
        await harness.ok("POST", "/voice/join", second.auth, { guild_id: other.id, channel_id: other.voice });
        const { relay: secondRelay, heard: secondHeard } = await listenRelay(harness, second);
        try {
          heard.length = 0;
          const one = await play(owner, first, [["salon", first.voice], ["station", "melodie"]]);
          const two = await play(owner, other, [["salon", other.voice], ["station", "melodie"]]);
          const firstDone = await finalMessage(owner, one, FINISHED);
          const secondDone = await finalMessage(owner, two, FINISHED);
          assert.equal(firstDone.content, "Lecture terminée : « melodie », 101 trame(s).");
          assert.equal(secondDone.content, "Lecture terminée : « melodie », 101 trame(s).");
          await until("both servers heard the melody", async () => (heard.length >= melody.length - 5 && secondHeard.length >= melody.length - 5 ? true : null), 10_000);
          assert.equal(followsMelody(heard), heard.length);
          assert.equal(followsMelody(secondHeard), secondHeard.length);
        } finally {
          secondRelay.close();
          await harness.api("POST", "/voice/leave", second.auth, {});
        }
      });
      await check(`${flavour} R6: stop answers when idle and interrupts a stalled stream`, async () => {
        const idle = await ask(harness, bot, owner, first.text, "radio", sub("stop", []));
        assert.equal((await ephemeral(owner, idle)).content, "Aucune lecture en cours sur ce serveur.");
        station.reset("stall");
        const playing = await play(owner, first, [["salon", first.voice], ["station", "direct"]]);
        await publicReply(owner, playing);
        await until("the stalled station was requested", async () => (station.requests > 0 ? true : null), 10_000);
        await sleep(1_500);
        const stopping = await ask(harness, bot, owner, first.text, "radio", sub("stop", []));
        assert.equal((await ephemeral(owner, stopping)).content, "Lecture arrêtée.");
        const done = await finalMessage(owner, playing, FINISHED, 15_000);
        const frames = /^Lecture arrêtée : « direct » après (\d+) trame\(s\)\.$/.exec(done.content as string);
        assert.ok(frames !== null, done.content as string);
        assert.ok(Number(frames[1]) < melody.length, "the playback stopped before the end of the stalled stream");
      });
      await check(`${flavour} R7: a stream that never comes back is reported`, async () => {
        station.reset("cut-forever");
        const accepted = await play(owner, first, [["salon", first.voice], ["station", "direct"]]);
        const done = await finalMessage(owner, accepted, FINISHED, 40_000);
        assert.match(done.content as string, /^Flux coupé : « direct » ne répond plus après \d+ trame\(s\)\.$/);
      });
    } finally {
      relay.close();
      await harness.api("POST", "/voice/leave", owner.auth, {});
    }
    assert.doesNotMatch(lines(harness, label), /Traceback/);
  } finally {
    await harness.stopChild(bot.process);
    await station.stop();
    await sleep(500);
  }
}

const TINY_PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==", "base64");
const AsyncFunction = Object.getPrototypeOf(async () => undefined).constructor as new (...args: string[]) => (...values: unknown[]) => Promise<unknown>;
const SDK_NAMES = Object.keys(sdk).filter((name) => /^[A-Za-z_$][\w$]*$/.test(name));

async function runExample(id: string, context: Record<string, unknown>): Promise<string[]> {
  const code = sdkExample(id, "ts");
  const run = new AsyncFunction("context", "sdk", `const { ${Object.keys(context).join(", ")} } = context;\nconst { ${SDK_NAMES.join(", ")} } = sdk;\n${code}`);
  const logged: string[] = [];
  const original = console.log;
  console.log = (...values: unknown[]) => {
    logged.push(values.map((value) => String(value)).join(" "));
  };
  try {
    await run(context, sdk);
  } finally {
    console.log = original;
  }
  return logged;
}

async function entries(source: AsyncIterable<sdk.AuditLogItem>): Promise<sdk.AuditLogItem[]> {
  const found: sdk.AuditLogItem[] = [];
  for await (const entry of source) {
    found.push(entry);
  }
  return found;
}

function changed(entry: sdk.AuditLogItem): Json {
  return (entry.changes ?? {}) as Json;
}

async function sdkFlow(t: TestContext, harness: Harness): Promise<void> {
  const owner = await harness.register("sdk3chef");
  const alice = await harness.register("sdk3alice");
  const carol = await harness.register("sdk3carol");
  const dave = await harness.register("sdk3dave");
  const haut = await harness.register("sdk3haut");
  const stranger = await harness.register("sdk3inconnu");
  const guild = await harness.guild(owner, "SDK 0.3");
  const other = await harness.guild(owner, "SDK 0.3 bis");
  for (const member of [alice, carol, dave, haut]) {
    await harness.join(owner, guild.id, member);
  }
  const app = await harness.application(owner, guild.id, "Robot 0.3", SWEEP_PERMISSIONS, COMMUNITY_INTENTS);
  await harness.ok("POST", `/applications/${app.id}/install`, owner.auth, { guild_id: other.id, permissions: SWEEP_PERMISSIONS });
  await harness.ok("PATCH", `/guilds/${guild.id}/roles/${app.roleId}`, owner.auth, { position: 10 });
  const moderatorRoleId = await role(harness, owner, guild.id, "Modérateurs", Permissions.MANAGE_MESSAGES, 3);
  const foundersRoleId = await role(harness, owner, guild.id, "Fondateurs", 0, 12);
  await grant(harness, owner, guild.id, haut, foundersRoleId);
  await harness.ok("PUT", `/friends/${app.botId}/block`, carol.auth, {});
  await harness.ok("PATCH", "/users/@me/settings", dave.auth, { ui: { dm_privacy: "friends_only" } });
  await harness.ok("PATCH", "/users/@me/settings", alice.auth, { ui: { dm_privacy: "guild_members" } });
  let skew = 0;
  let requests = 0;
  const voiceSockets: WebSocket[] = [];
  const bot = new sdk.RcordBot({
    token: app.token,
    baseUrl: harness.base,
    intents: COMMUNITY_INTENTS,
    logger: sdk.silentLogger,
    clock: () => Date.now() + skew,
    fetch: (input, init) => {
      requests += 1;
      return fetch(input, init);
    },
    createVoiceSocket: (url) => {
      const socket = new WebSocket(url);
      voiceSockets.push(socket);
      return socket;
    },
  });
  const check = checker(t, harness, "sdk-ts");
  let lateError: unknown = null;
  let secretError: unknown = null;
  try {
    await bot.start();
    await runExample("context-menu", { bot });
    await runExample("defer", { bot });
    bot.commands.userCommand(
      "Analyse lente",
      async (interaction) => {
        await sdk.sleep(2_500);
        await interaction.reply("Analyse terminée.");
      },
      { autoDefer: true },
    );
    bot.commands.command({
      data: new sdk.SlashCommandBuilder().setName("rappel").setDescription("Rappel après le délai du jeton"),
      run: async (interaction) => {
        await interaction.reply("Rappel noté.");
        skew = 16 * 60_000;
        try {
          await runExample("expired", { bot, interaction });
        } finally {
          skew = 0;
        }
      },
    });
    bot.commands.command({
      data: new sdk.SlashCommandBuilder().setName("tardif").setDescription("Répond après l'échéance du serveur"),
      run: async (interaction) => {
        skew = -6_000;
        await sdk.sleep(6_000);
        try {
          await interaction.reply("Trop tard.");
        } catch (error) {
          lateError = error;
        } finally {
          skew = 0;
        }
      },
    });
    bot.commands.command({
      data: new sdk.SlashCommandBuilder().setName("export").setDescription("Exporte les membres"),
      run: async (interaction) => {
        await runExample("reply-files", { bot, interaction });
        await interaction.followUp({ content: "Annexe publique.", files: [{ source: new TextEncoder().encode("annexe"), name: "annexe.txt" }] });
        await interaction.editReply({ content: "Voici l'export des membres, complété.", files: [{ source: new TextEncoder().encode("complément"), name: "complement.txt" }] });
      },
    });
    bot.commands.command({
      data: new sdk.SlashCommandBuilder().setName("bilan").setDescription("Bilan lent rendu public"),
      autoDefer: { ephemeral: true },
      run: async (interaction) => {
        await sdk.sleep(4_500);
        await interaction.reply("Bilan public.");
      },
    });
    bot.commands.command({
      data: new sdk.SlashCommandBuilder().setName("secret").setDescription("Fichier refusé par une réponse éphémère"),
      run: async (interaction) => {
        await interaction.defer({ ephemeral: true });
        const files = await sdk.prepareFiles([{ source: new TextEncoder().encode("secret"), name: "secret.txt" }]);
        try {
          await bot.rest.patch(`/interactions/${interaction.id}/${encodeURIComponent(interaction.token)}/messages/@original`, { content: "Secret" }, { auth: false, files });
        } catch (error) {
          secretError = error;
        }
        await interaction.editReply("Rien à joindre ici.");
      },
    });
    await bot.syncCommands();
    const listed = (await harness.ok("GET", `/guilds/${guild.id}/commands`, owner.auth)) as Json[];
    const commandOf = (name: string, type: number): Json => {
      const found = listed.find((entry) => entry.name === name && (entry.type ?? 1) === type && entry.application_id === app.id);
      assert.ok(found !== undefined, `${name} (${type}) is registered: ${JSON.stringify(listed)}`);
      return found;
    };
    const slash = (name: string): Promise<Json> => harness.interact(owner, { type: "command", channel_id: guild.text, command_id: commandOf(name, 1).id, options: [] });

    await check("TS context menus: targets, default member permissions, modal and the 5-menu limit", async () => {
      const accepted = await harness.interact(owner, { type: "user_command", channel_id: guild.text, command_id: commandOf("Profil rapide", 2).id, target_id: alice.id });
      assert.equal(accepted.deadline_ms, 3_000);
      assert.equal((await ephemeral(owner, accepted)).content, `${alice.name} a 0 rôle(s).`);
      const target = await harness.ok("POST", `/channels/${guild.text}/messages`, alice.auth, { content: "Message à signaler" });
      const opened = await harness.interact(owner, { type: "message_command", channel_id: guild.text, command_id: commandOf("Signaler", 3).id, target_id: target.id });
      const modal = await owner.watcher.next("INTERACTION_MODAL_CREATE", (data) => data.interaction_id === opened.id);
      assert.equal(modal.custom_id, `signaler:${target.id as string}`);
      assert.equal(modal.title, "Signaler un message");
      const visible = (await harness.ok("GET", `/guilds/${guild.id}/commands`, alice.auth)) as Json[];
      assert.ok(!visible.some((entry) => entry.name === "Signaler"), "a member without Manage Messages does not see Signaler");
      const refused = await harness.api("POST", "/interactions", alice.auth, { type: "message_command", channel_id: guild.text, command_id: commandOf("Signaler", 3).id, target_id: target.id });
      assert.equal(refused.status, 403);
      const menus = Array.from({ length: 6 }, (_, index) => sdk.ContextMenuCommandBuilder.user(`Menu ${index}`).toJSON());
      assert.throws(() => sdk.validateCommands(menus), sdk.BuilderError);
      await assert.rejects(bot.api.setCommands(app.id, menus, guild.id), sdk.ContextMenuLimitError);
    });

    await check("TS automatic defer, client-side token expiry and server-side expiry", async () => {
      const report = await slash("rapport");
      const thinking = await owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === report.id, 8_000);
      assert.equal(thinking.app.interaction.deferred, true);
      const ready = await owner.watcher.next("MESSAGE_UPDATE", (message) => message.id === thinking.id, 10_000);
      assert.equal(ready.content, "Rapport prêt : 12 nouveaux membres cette semaine.");
      const slow = await harness.interact(owner, { type: "user_command", channel_id: guild.text, command_id: commandOf("Analyse lente", 2).id, target_id: alice.id });
      const deferred = await owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === slow.id, 5_000);
      assert.equal(deferred.app.interaction.deferred, true);
      assert.equal(deferred.app.interaction.context_menu, true);
      assert.equal((await owner.watcher.next("MESSAGE_UPDATE", (message) => message.id === deferred.id, 8_000)).content, "Analyse terminée.");
      const reminder = await slash("rappel");
      assert.equal((await publicReply(owner, reminder)).content, "Rappel noté.");
      const fallback = await owner.watcher.next("MESSAGE_CREATE", (message) => message.channel_id === guild.text && message.author_id === app.botId && message.content === "Le rapport est prêt.");
      assert.equal(fallback.app?.interaction, undefined, "posted in the channel, not through the expired token");
      const summary = await slash("bilan");
      const placeholder = await owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === summary.id, 8_000);
      assert.equal(placeholder.app.ephemeral, true);
      assert.equal(placeholder.app.interaction.deferred, true);
      const shared = await owner.watcher.next("MESSAGE_CREATE", (message) => message.channel_id === guild.text && message.author_id === app.botId && message.content === "Bilan public.", 8_000);
      assert.notEqual(shared.app?.ephemeral, true);
      await owner.watcher.next("MESSAGE_DELETE", (removed) => removed.id === placeholder.id, 8_000);
      await slash("tardif");
      await until("the late answer failed", async () => (lateError !== null ? true : null), 15_000);
      assert.ok(lateError instanceof sdk.InteractionExpiredError, String(lateError));
      assert.equal(lateError.phase, "response");
      assert.ok(lateError.cause instanceof sdk.NotFoundError);
    });

    await check("TS files: path, bytes, description, spoiler, attachment:// and edits", async () => {
      const folder = join(harness.dataDir, "fichiers-ts");
      mkdirSync(folder, { recursive: true });
      writeFileSync(join(folder, "courbe.png"), TINY_PNG);
      const previous = process.cwd();
      process.chdir(folder);
      try {
        await runExample("files", { bot, channelId: guild.text });
      } finally {
        process.chdir(previous);
      }
      const posted = await owner.watcher.next("MESSAGE_CREATE", (message) => message.channel_id === guild.text && message.author_id === app.botId && (message.attachments ?? []).length === 2);
      const byName = new Map((posted.attachments as Json[]).map((attachment) => [attachment.filename as string, attachment]));
      assert.equal(byName.get("courbe.png")?.description, "Courbe des inscriptions");
      assert.equal(byName.get("total.txt")?.spoiler, true);
      const image = String(posted.app.embeds[0].image.url);
      assert.ok(!image.startsWith("attachment://") && image.includes("attachment"), image);
      const appended = await bot.editMessage(guild.text, posted.id as string, { content: "Mise à jour", files: [{ source: new TextEncoder().encode("annexe"), name: "annexe.txt" }] });
      assert.equal(appended.attachments?.length, 3);
      const trimmed = await bot.editMessage(guild.text, posted.id as string, {
        attachments: [byName.get("courbe.png")?.id as string],
        files: [{ source: new TextEncoder().encode("résumé"), name: "resume.txt", description: "Résumé" }],
      });
      assert.deepEqual((trimmed.attachments ?? []).map((attachment) => attachment.filename).sort(), ["courbe.png", "resume.txt"]);
      await assert.rejects(bot.editMessage(guild.text, posted.id as string, { files: [{ source: new Uint8Array([1]), name: "x.txt", description: "x" }] }), sdk.BuilderError);
      await assert.rejects(
        bot.sendMessage(guild.text, { embeds: [new sdk.EmbedBuilder().setTitle("Absent").setImage("attachment://absent.png")], files: [{ source: new TextEncoder().encode("x"), name: "autre.txt" }] }),
        sdk.EmbedAttachmentError,
      );
      const eleven = Array.from({ length: 11 }, (_, index) => ({ name: `f${index}.txt`, data: new TextEncoder().encode("x"), contentType: "text/plain", spoiler: false }));
      await assert.rejects(bot.rest.post(`/channels/${guild.text}/messages`, { content: "onze" }, { files: eleven }), sdk.FilesLimitError);
      await assert.rejects(sdk.prepareFiles(eleven.map((file) => ({ source: file.data, name: file.name }))), sdk.BuilderError);
      const exported = await slash("export");
      const answer = await owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === exported.id && message.app?.ephemeral !== true);
      assert.deepEqual(
        (answer.attachments as Json[]).map((attachment) => [attachment.filename, attachment.description]),
        [["membres.csv", "Export CSV"]],
      );
      assert.equal((await ephemeral(owner, exported)).content, "Une réponse éphémère ne peut pas porter de fichier.");
      const annex = await owner.watcher.next("MESSAGE_CREATE", (message) => message.channel_id === guild.text && message.content === "Annexe publique.");
      assert.deepEqual((annex.attachments as Json[]).map((attachment) => attachment.filename), ["annexe.txt"]);
      await owner.watcher.next("MESSAGE_UPDATE", (message) => message.id === answer.id && message.content === "Voici l'export des membres, complété.");
      const completed = await harness.ok("GET", `/channels/${guild.text}/messages/${answer.id as string}`, owner.auth);
      assert.deepEqual((completed.attachments as Json[]).map((attachment) => attachment.filename).sort(), ["complement.txt", "membres.csv"]);
      await slash("secret");
      await until("the server refused the ephemeral file", async () => (secretError !== null ? true : null), 10_000);
      assert.ok(secretError instanceof sdk.EphemeralFilesError, String(secretError));
      assert.equal(secretError.code, 40111);
      assert.equal(secretError.codeName, "EPHEMERAL_FILES");
    });

    await check("TS direct messages: success and the three refusals", async () => {
      assert.deepEqual(await runExample("dm", { bot, memberId: alice.id }), []);
      assert.deepEqual(await runExample("dm", { bot, memberId: dave.id }), ["ses messages privés sont réservés à ses amis"]);
      assert.deepEqual(await runExample("dm", { bot, memberId: carol.id }), ["le robot est bloqué"]);
      assert.deepEqual(await runExample("dm", { bot, memberId: stranger.id }), ["aucun serveur en commun"]);
      const conversations = (await harness.ok("GET", "/dms", alice.auth)) as Json[];
      const opened = conversations.find((conversation) => (conversation.recipients as Json[]).some((user) => user.id === app.botId));
      assert.ok(opened !== undefined, "the bot opened a conversation with alice");
      const history = (await harness.ok("GET", `/dms/${opened.id as string}/messages`, alice.auth)) as Json[];
      assert.ok(history.some((message) => message.content === "Bienvenue sur le serveur !"));
      await assert.rejects(bot.sendDm(alice.id, { content: "x", embeds: [] } as never), sdk.BuilderError);
    });

    await check("TS channel overwrites: write, read, remove, audit reason, refusals and effective permissions", async () => {
      const logged = await runExample("permissions", { bot, channelId: guild.text, guildId: guild.id, moderatorRoleId });
      assert.equal(logged.length, 1);
      assert.ok(logged[0]?.includes(`role ${guild.id} : SEND_MESSAGES`), logged[0]);
      const remaining = await bot.permissionOverwrites(guild.text);
      assert.deepEqual(
        remaining.map((overwrite) => [overwrite.id, overwrite.type, overwrite.allow, overwrite.deny]),
        [[moderatorRoleId, "role", Permissions.SEND_MESSAGES, 0]],
      );
      const created = await entries(bot.auditLogs(guild.id, { action: "overwrite_create", limit: 10 }));
      assert.equal(created.find((entry) => changed(entry).target_id === guild.id)?.reason, "Verrouillage pendant l'annonce");
      const removed = await entries(bot.auditLogs(guild.id, { action: "overwrite_delete", limit: 10 }));
      assert.equal(removed.find((entry) => changed(entry).target_id === guild.id)?.reason, "Fin de l'annonce");
      const aliceUser = (await bot.api.member(guild.id, alice.id)).user;
      const typed = await bot.setPermissions(guild.text, aliceUser, { deny: Permissions.ADD_REACTIONS });
      assert.deepEqual(typed, { id: alice.id, type: "member", allow: 0, deny: Permissions.ADD_REACTIONS });
      await until("the cache saw the member overwrite", async () => ((bot.cache.getChannel(guild.text)?.permission_overwrites ?? []).some((entry) => entry.id === alice.id) ? true : null), 5_000);
      const seen = await harness.ok("GET", `/channels/${guild.text}/permissions`, alice.auth);
      assert.equal(await bot.cache.memberChannelPermissions(guild.text, alice.id), seen.permissions);
      assert.equal(await bot.cache.memberChannelPermissions(guild.text, app.botId), (await bot.api.channelPermissions(guild.text)).permissions);
      await bot.removePermissions(guild.text, alice.id);
      await assert.rejects(bot.setPermissions(guild.text, moderatorRoleId, { allow: Permissions.PRIORITY_SPEAKER }), sdk.OverwriteNotHeldError);
      await assert.rejects(bot.setPermissions(guild.text, moderatorRoleId, { allow: Permissions.MANAGE_ROLES }), sdk.OverwriteManageRolesError);
      await assert.rejects(bot.setPermissions(guild.text, foundersRoleId, { deny: Permissions.ADD_REACTIONS }), sdk.OverwriteRoleAboveError);
      await bot.removePermissions(guild.text, moderatorRoleId);
    });

    await check("TS timeouts: text durations, lifting, local refusals and hierarchy", async () => {
      await runExample("timeout", { bot, guildId: guild.id, memberId: alice.id });
      const lifted = await harness.ok("GET", `/guilds/${guild.id}/members/${alice.id}`, owner.auth);
      assert.equal(lifted.timed_out_until ?? null, null);
      const before = requests;
      await assert.rejects(bot.timeout(guild.id, alice.id, "5s"), sdk.BuilderError);
      await assert.rejects(bot.timeout(guild.id, alice.id, "29d"), sdk.BuilderError);
      await assert.rejects(bot.timeout(guild.id, alice.id, "3 ans"), sdk.BuilderError);
      assert.equal(requests, before, "out-of-range durations never reach the server");
      const muted = await bot.timeout(guild.id, alice.id, 600, { reason: "Dix minutes" });
      assert.ok(Math.abs((muted.communication_disabled_until ?? 0) - (Date.now() / 1000 + 600)) < 60);
      await bot.untimeout(guild.id, { id: alice.id });
      await assert.rejects(bot.timeout(guild.id, haut.id, "1m"), sdk.ForbiddenError);
    });

    await check("TS audit log: documented loop, pages in both directions", async () => {
      const name = bot.user?.username ?? "?";
      const logged = await runExample("audit-log", { bot, guildId: guild.id });
      assert.ok(logged.includes(`${name} → ${alice.id} : Spam répété`), JSON.stringify(logged));
      const newest = await entries(bot.auditLogs(guild.id, { user: app.botId, action: "member_timeout", pageSize: 2, limit: null }));
      assert.ok(newest.length >= 3, JSON.stringify(newest.map((entry) => entry.id)));
      assert.equal(new Set(newest.map((entry) => entry.id)).size, newest.length);
      assert.ok(newest.every((entry) => entry.actor?.id === app.botId));
      const oldest = await entries(bot.auditLogs(guild.id, { user: app.botId, action: "member_timeout", pageSize: 2, limit: null, after: "1" }));
      assert.deepEqual(
        oldest.map((entry) => entry.id),
        [...newest].reverse().map((entry) => entry.id),
      );
    });

    await check("TS bulk delete, voice channels and categories", async () => {
      for (const content of ["un", "deux", "trois"]) {
        await harness.ok("POST", `/channels/${guild.text}/messages`, owner.auth, { content });
      }
      const logged = await runExample("bulk-delete", { bot, channelId: guild.text });
      assert.match(logged[0] ?? "", /^\d+ message\(s\) supprimé\(s\)$/);
      assert.equal(await auditReason(harness, owner, guild.id, "message_bulk_delete", null), "Nettoyage après un raid");
      await assert.rejects(bot.bulkDelete(guild.text, ["1"]), sdk.BuilderError);
      await assert.rejects(bot.bulkDelete(guild.text, Array.from({ length: 101 }, (_, index) => String(index + 1))), sdk.BuilderError);
      await runExample("voice-channels", { bot, guildId: guild.id });
      const created = await entries(bot.auditLogs(guild.id, { user: app.botId, action: "channel_create", limit: 5 }));
      const category = created.find((entry) => changed(entry).new?.kind === "category");
      const lounge = created.find((entry) => changed(entry).new?.kind === "voice");
      assert.equal(category?.reason, "Soirée jeux");
      assert.equal(changed(lounge as sdk.AuditLogItem).new?.parent_id, changed(category as sdk.AuditLogItem).new?.id);
      const updated = await entries(bot.auditLogs(guild.id, { user: app.botId, action: "channel_update", limit: 10 }));
      assert.ok(updated.some((entry) => changed(entry).new?.name === "Salon calme" && changed(entry).new?.user_limit === 3));
      assert.ok(updated.some((entry) => changed(entry).new?.name === "Salon détente" && changed(entry).new?.user_limit === 5));
      const deleted = await entries(bot.auditLogs(guild.id, { user: app.botId, action: "channel_delete", limit: 5 }));
      assert.equal(deleted.find((entry) => changed(entry).old?.kind === "voice")?.reason, "Soirée terminée");
      assert.ok(deleted.some((entry) => changed(entry).old?.kind === "category"));
    });

    await check("TS voice in two servers through rcord-voice, closed when the bot leaves, paused across a cut", async () => {
      const injected = async (channelId: string): Promise<boolean> => {
        const status = await harness.sfuStatus();
        return (status.participants as Json[]).some((entry) => entry.user_id === app.botId && entry.injected === true && entry.channel_id === channelId);
      };
      const running = runExample("voice-guilds", { bot, firstGuildId: guild.id, firstChannelId: guild.voice, secondGuildId: other.id, secondChannelId: other.voice });
      await until("feeds in both servers", async () => ((await injected(guild.voice)) && (await injected(other.voice)) ? true : null), 10_000);
      assert.deepEqual(await running, ["2 connexions, 100 et 100 trames"]);
      const second = bot.voiceConnection(other.id);
      assert.ok(second !== null);
      const left = new Promise<sdk.DisconnectReason>((resolve) => second.on("disconnect", (info) => resolve(info.reason)));
      await bot.api.leaveGuild(other.id);
      assert.equal(await left, "guild_left");
      assert.equal(bot.voiceConnection(other.id), null);
      const first = bot.voiceConnection(guild.id);
      assert.ok(first !== null && first.ready);
      const playing = first.play(sdk.oggOpusPackets(readFileSync(melodyFile)));
      await sleep(600);
      for (const socket of voiceSockets) {
        if (socket.readyState === WebSocket.OPEN) {
          socket.close(4000, "test cut");
        }
      }
      const result = await playing;
      assert.equal(result.sent, melody.length);
      assert.equal(result.dropped, 0);
      assert.ok(result.interruptions >= 1, JSON.stringify(result));
      assert.equal(first.ready, true);
    });

    await check("TS typed errors and helpers from the documentation", async () => {
      const refused = await runExample("errors", { bot, guildId: guild.id, memberId: haut.id });
      assert.equal(refused.length, 1);
      assert.match(refused[0] ?? "", /^refus 403 40003 FORBIDDEN : the bot lacks a permission needed for this action \[40003 FORBIDDEN\] on DELETE \/guilds\/\d+\/members\/\d+/);
      const helpers = await runExample("helpers", { bot, channelId: guild.text, memberId: alice.id });
      assert.deepEqual(helpers, ["peut écrire"]);
      const pause = await owner.watcher.next("MESSAGE_CREATE", (message) => message.channel_id === guild.text && String(message.content).startsWith("Pause de"));
      assert.match(pause.content as string, /^Pause de 1 h 30 min, reprise <t:\d+:R>\.$/);
    });
  } finally {
    bot.stop();
  }
}

test("J50b: every new SDK 0.3 function against rcord-server and rcord-voice", { timeout: 600_000 }, async (context) => {
  const harness = new Harness("j50b-sdk", true);
  try {
    await harness.start();
    await context.test("TypeScript SDK 0.3", skipped("TypeScript SDK 0.3"), async (t) => {
      await sdkFlow(t, harness);
    });
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    await harness.stop();
  }
});

const FLAVOURS: ReadonlyArray<[string, string, string[]]> = [
  ["TS", process.execPath, [join(sdkRoot, "examples", "community-bot.ts")]],
  ["Python", python, ["-B", join(repoRoot, "sdk", "python", "examples", "community_bot.py")]],
];

test("J50b: the community bots moderate and play the radio correctly", { timeout: 1_200_000 }, async (context) => {
  const harness = new Harness("j50b-bots", false);
  try {
    await harness.start();
    for (const [flavour, commandLine, args] of FLAVOURS) {
      await context.test(`${flavour} /mod fixes`, skipped(`${flavour} /mod fixes`), async (t) => {
        await moderationFixes(t, harness, flavour, commandLine, args);
      });
      await context.test(`${flavour} /radio fixes`, skipped(`${flavour} /radio fixes`), async (t) => {
        await radioFixes(t, harness, flavour, commandLine, args);
      });
    }
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    await harness.stop();
  }
});
