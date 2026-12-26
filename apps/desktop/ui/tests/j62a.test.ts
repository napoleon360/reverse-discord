import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";
import { initSync, VoiceMls } from "../src/lib/mls/rcord_mls_wasm.js";
import {
  IDLE_MLS,
  KEY_PACKAGE_BUDGET,
  KEY_PACKAGE_REFILL_MS,
  MLS_NOTICES,
  MlsDriver,
  OP_COMMIT,
  OP_FAILURE,
  OP_GROUP_INFO,
  OP_KEY_PACKAGE,
  OP_WITHDRAW,
  PackageReserve,
  RETRY_MS,
  shortAuthenticator,
} from "../src/lib/voiceMlsDriver.ts";
import type { MlsEngine, MlsLink, MlsReply, MlsView } from "../src/lib/voiceMlsDriver.ts";

const MLS_DIR = new URL("../src/lib/mls/", import.meta.url);
const CHANNEL = "128480289189134338";
const OTHER_CHANNEL = "128480289189134339";
const GROUP_ID = "AAECAwQFBgcICQoLDA0ODw==";

initSync({ module: readFileSync(new URL("rcord_mls_wasm_bg.wasm", MLS_DIR)) });

function serverKey(): string {
  return new Relay().key;
}

function vector(bytes: Uint8Array): Buffer {
  const { length } = bytes;
  const head = length < 64 ? [length] : [0x40 | (length >> 8), length & 0xff];
  return Buffer.concat([Buffer.from(head), bytes]);
}

class Relay {
  private readonly pair = generateKeyPairSync("ed25519");

  get key(): string {
    return this.pair.publicKey.export({ format: "der", type: "spki" }).subarray(-32).toString("base64");
  }

  admission(epoch: number, keyPackage: string): string {
    const at = Buffer.alloc(8);
    at.writeBigUInt64BE(BigInt(epoch));
    const framed = Buffer.concat([
      Buffer.from([0, 1, 0, 1]),
      vector(Buffer.from(GROUP_ID, "base64")),
      at,
      Buffer.from([2, 0, 0, 0, 0]),
      vector(Buffer.alloc(0)),
      Buffer.from([2, 0, 1]),
      Buffer.from(keyPackage, "base64").subarray(4),
    ]);
    const signed = Buffer.concat([vector(Buffer.from("MLS 1.0 FramedContentTBS")), vector(framed)]);
    return Buffer.concat([framed, vector(sign(null, signed, this.pair.privateKey))]).toString("base64");
  }
}

type Sent = { op: number; data: Record<string, unknown> };
type Timer = { run: () => void; ms: number; cancelled: boolean };

class Harness {
  sent: Sent[] = [];
  views: MlsView[] = [];
  timers: Timer[] = [];
  clock = 1_000_000;
  online = true;
  people: string[] = ["42"];
  opened = 0;
  takenBack = 0;
  agreements: string[][] = [];
  losses = 0;
  reserve = new PackageReserve();
  open: (userId: string) => MlsEngine | undefined = (userId) => {
    this.opened += 1;
    const engine = VoiceMls.open(userId);
    assert.ok(engine !== undefined);
    const rejected = (): MlsReply => {
      this.takenBack += 1;
      return VoiceMls.prototype.rejected.call(engine);
    };
    return Object.assign(engine, { rejected });
  };

  link(): MlsLink {
    return {
      open: (userId) => this.open(userId),
      send: (op, data) => {
        this.sent.push({ op, data });
        return this.online;
      },
      roster: () => this.people,
      publish: (view) => this.views.push(view),
      agreed: (engine) => this.agreements.push(engine.members()),
      lost: () => {
        this.losses += 1;
      },
      reserve: this.reserve,
      now: () => this.clock,
      later: (run, ms) => {
        const timer: Timer = { run: () => undefined, ms, cancelled: false };
        timer.run = () => {
          timer.cancelled = true;
          run();
        };
        this.timers.push(timer);
        return timer as unknown as ReturnType<typeof setTimeout>;
      },
      cancel: (handle) => {
        (handle as unknown as Timer).cancelled = true;
      },
    };
  }

  last(): MlsView {
    const view = this.views.at(-1);
    assert.ok(view !== undefined, "une vue publiée");
    return view;
  }

  keyPackages(): Sent[] {
    return this.sent.filter((entry) => entry.op === OP_KEY_PACKAGE);
  }

  pending(): Timer[] {
    return this.timers.filter((timer) => !timer.cancelled);
  }
}

function started(harness: Harness): { driver: MlsDriver; key: string } {
  const driver = new MlsDriver(harness.link(), CHANNEL, "42");
  driver.start();
  const published = harness.keyPackages().at(-1);
  assert.ok(published !== undefined);
  assert.equal(typeof published.data.key_package, "string");
  return { driver, key: currentKey(driver) };
}

function currentKey(driver: MlsDriver): string {
  return (driver as unknown as { key: string }).key;
}

function founded(harness: Harness): { driver: MlsDriver; key: string } {
  const { driver, key } = started(harness);
  driver.receive("VOICE_MLS_EXTERNAL_SENDER", {
    channel_id: CHANNEL,
    to: key,
    signature_key: serverKey(),
    identity: "rcord-voice-ds",
    ciphersuite: 1,
  });
  driver.receive("VOICE_MLS_CREATE", { channel_id: CHANNEL, to: key, group_id: GROUP_ID });
  return { driver, key };
}

type Commit = { epoch: number; commit: string; welcome: string };
type Seat = { harness: Harness; driver: MlsDriver; key: string };

class Call {
  readonly relay = new Relay();
  readonly seats: Seat[] = [];

  constructor() {
    this.seats = ["42", "43"].map((userId) => {
      const harness = new Harness();
      harness.people = ["42", "43", "44", "45"];
      const driver = new MlsDriver(harness.link(), CHANNEL, userId);
      driver.start();
      const seat = { harness, driver, key: currentKey(driver) };
      this.tell(seat, "VOICE_MLS_EXTERNAL_SENDER", { signature_key: this.relay.key, identity: "rcord-voice-ds" });
      return seat;
    });
    const [first, second] = this.seats;
    this.tell(first, "VOICE_MLS_CREATE", { group_id: GROUP_ID });
    const keyPackage = second.harness.keyPackages()[0].data.key_package as string;
    this.announce([first], 0, this.relay.admission(0, keyPackage), "42");
    this.accept([first], this.submitted(first), second);
    this.assertShared(1);
  }

  tell(seat: Seat, event: string, payload: Record<string, unknown>): void {
    seat.driver.receive(event, { channel_id: CHANNEL, to: seat.key, ...payload });
  }

  newcomer(userId: string, epoch: number): string {
    const engine = VoiceMls.open(userId);
    assert.ok(engine !== undefined);
    return this.relay.admission(epoch, engine.key_package());
  }

  announce(seats: Seat[], epoch: number, admission: string, committer: string): void {
    for (const seat of seats) {
      this.tell(seat, "VOICE_MLS_PROPOSALS", { group_id: GROUP_ID, epoch, proposals: [admission], committer });
    }
  }

  submitted(seat: Seat): Commit {
    const last = seat.harness.sent.filter((entry) => entry.op === OP_COMMIT).at(-1);
    assert.ok(last !== undefined);
    return last.data as Commit;
  }

  accept(seats: Seat[], { epoch, commit, welcome }: Commit, joining?: Seat): void {
    for (const seat of seats) {
      this.tell(seat, "VOICE_MLS_COMMIT", { group_id: GROUP_ID, epoch: epoch + 1, commit });
    }
    if (joining !== undefined) {
      const tag = Buffer.from(commit, "base64").subarray(-66, -33).toString("base64");
      const opened = { group_id: GROUP_ID, epoch: epoch + 1, welcome, confirmation_tag: tag };
      this.tell(joining, "VOICE_MLS_WELCOME", opened);
    }
  }

  refuse(seat: Seat, reason: string, expected?: number): void {
    const refusal = { op: OP_COMMIT, reason, expected_epoch: expected };
    this.tell(seat, "VOICE_MLS_REJECTED", reason === "rate_limited" ? { ...refusal, to: undefined } : refusal);
  }

  assertShared(epoch: number): void {
    const [first, second] = this.seats.map(({ driver }) => driver.view());
    assert.equal(first.epoch, epoch);
    assert.equal(second.epoch, epoch);
    assert.equal(first.phase, "synced");
    assert.match(first.authenticator ?? "", /^[0-9a-f]{64}$/);
    assert.equal(first.authenticator, second.authenticator);
  }

  stop(): void {
    for (const { driver } of this.seats) {
      driver.stop();
    }
  }
}

test("the committed module matches its recorded fingerprints and loads with its glue", () => {
  const recorded = new Map(
    readFileSync(new URL("rcord-mls.sha256", MLS_DIR), "utf8")
      .trim()
      .split("\n")
      .map((line) => {
        const [sum, name] = line.split("  ");
        return [name.trim(), sum] as const;
      }),
  );
  for (const file of ["rcord_mls_wasm_bg.wasm", "rcord_mls_wasm.js"]) {
    const sum = createHash("sha256").update(readFileSync(new URL(file, MLS_DIR))).digest("hex");
    assert.equal(sum, recorded.get(file), file);
  }
  const glue = readFileSync(new URL("rcord_mls_wasm.js", MLS_DIR), "utf8");
  assert.doesNotMatch(glue, /\beval\(|new Function|export_secret/);
  assert.equal(typeof VoiceMls.open, "function");
});

test("a founder publishes its key package, founds the group and hands the server only public state", () => {
  const harness = new Harness();
  const { driver } = founded(harness);
  const view = driver.view();
  assert.equal(view.phase, "synced");
  assert.equal(view.epoch, 0);
  assert.deepEqual(view.members, ["42"]);
  assert.match(view.authenticator ?? "", /^[0-9a-f]{64}$/);
  const groupInfo = harness.sent.find((entry) => entry.op === OP_GROUP_INFO);
  assert.ok(groupInfo !== undefined);
  assert.deepEqual(Object.keys(groupInfo.data).sort(), ["group_id", "group_info", "ratchet_tree"]);
  assert.equal(groupInfo.data.group_id, GROUP_ID);
  const authenticator = view.authenticator ?? "";
  for (const entry of harness.sent) {
    assert.ok(!JSON.stringify(entry.data).includes(authenticator));
  }
  assert.deepEqual(
    harness.views.map((entry) => entry.phase),
    ["waiting", "founding", "synced"],
  );
  driver.stop();
  assert.deepEqual(harness.last(), IDLE_MLS);
});

test("events for another session, another channel or a forged server key are left alone", () => {
  const harness = new Harness();
  const { driver, key } = started(harness);
  driver.receive("VOICE_MLS_CREATE", { channel_id: CHANNEL, to: "someone-else", group_id: GROUP_ID });
  driver.receive("VOICE_MLS_CREATE", { channel_id: OTHER_CHANNEL, to: key, group_id: GROUP_ID });
  driver.receive("VOICE_MLS_REJECTED", { channel_id: OTHER_CHANNEL, op: OP_KEY_PACKAGE, reason: "unsupported" });
  assert.equal(driver.view().phase, "waiting");
  assert.equal(harness.sent.length, 1);
  driver.receive("VOICE_MLS_EXTERNAL_SENDER", {
    channel_id: CHANNEL,
    to: key,
    signature_key: serverKey(),
    identity: "intrus",
  });
  assert.equal(harness.keyPackages().length, 2, "a foreign external sender forces a fresh session");
  assert.notEqual(currentKey(driver), key);
  driver.stop();
});

test("proposals the client cannot check and an unknown commit make it start over", () => {
  const harness = new Harness();
  const { driver, key } = founded(harness);
  driver.receive("VOICE_MLS_PROPOSALS", {
    channel_id: CHANNEL,
    to: key,
    group_id: GROUP_ID,
    epoch: 0,
    proposals: ["AAAA"],
    committer: "42",
  });
  assert.equal(harness.keyPackages().length, 2);
  assert.equal(driver.view().phase, "waiting");
  assert.equal(driver.view().epoch, null);
  const fresh = currentKey(driver);
  driver.receive("VOICE_MLS_COMMIT", { channel_id: CHANNEL, to: fresh, group_id: GROUP_ID, epoch: 0, commit: "AAAA" });
  assert.equal(harness.keyPackages().length, 2, "a session still waiting for its welcome ignores commits");
  driver.receive("VOICE_MLS_PROPOSALS", { channel_id: CHANNEL, to: fresh, epoch: "1" });
  assert.equal(harness.keyPackages().length, 3, "a malformed batch is treated as a desync");
  driver.stop();
});

test("a welcome the session cannot open is reported before starting over and a refused report changes nothing", () => {
  const harness = new Harness();
  const { driver, key } = started(harness);
  driver.receive("VOICE_MLS_EXTERNAL_SENDER", {
    channel_id: CHANNEL,
    to: key,
    signature_key: serverKey(),
    identity: "rcord-voice-ds",
    ciphersuite: 1,
  });
  driver.receive("VOICE_MLS_WELCOME", { channel_id: CHANNEL, to: key, group_id: GROUP_ID, epoch: 3, welcome: "AAAA" });
  assert.equal(harness.keyPackages().length, 2, "a welcome without its confirmation tag forces a fresh session");
  assert.equal(harness.sent.filter((entry) => entry.op === OP_FAILURE).length, 0);
  const fresh = currentKey(driver);
  driver.receive("VOICE_MLS_EXTERNAL_SENDER", {
    channel_id: CHANNEL,
    to: fresh,
    signature_key: serverKey(),
    identity: "rcord-voice-ds",
    ciphersuite: 1,
  });
  driver.receive("VOICE_MLS_WELCOME", {
    channel_id: CHANNEL,
    to: fresh,
    group_id: GROUP_ID,
    epoch: 3,
    welcome: "AAAA",
    confirmation_tag: "AAAA",
  });
  const report = harness.sent.findIndex((entry) => entry.op === OP_FAILURE);
  assert.ok(report >= 0, "the corrupt welcome is reported");
  assert.deepEqual(harness.sent[report].data, { group_id: GROUP_ID, epoch: 3 });
  assert.equal(harness.sent.at(-1)?.op, OP_KEY_PACKAGE);
  assert.ok(report < harness.sent.length - 1, "the report leaves before the new key package");
  assert.equal(harness.keyPackages().length, 3);
  const after = currentKey(driver);
  driver.receive("VOICE_MLS_REJECTED", { channel_id: CHANNEL, op: OP_FAILURE, reason: "rate_limited" });
  driver.receive("VOICE_MLS_REJECTED", { channel_id: CHANNEL, to: after, op: OP_FAILURE, reason: "invalid" });
  assert.equal(harness.keyPackages().length, 3);
  assert.equal(currentKey(driver), after);
  assert.equal(driver.view().phase, "waiting");
  assert.equal(harness.pending().length, 0);
  driver.stop();
});

test("a refused commit restores the pending state and keeps the epoch", () => {
  const harness = new Harness();
  const { driver, key } = founded(harness);
  driver.receive("VOICE_MLS_REJECTED", {
    channel_id: CHANNEL,
    to: key,
    op: OP_COMMIT,
    reason: "stale_epoch",
    expected_epoch: 1,
  });
  assert.equal(driver.view().phase, "synced");
  assert.equal(driver.view().epoch, 0);
  assert.equal(harness.keyPackages().length, 1);
  driver.receive("VOICE_MLS_REJECTED", { channel_id: CHANNEL, to: key, op: OP_GROUP_INFO, reason: "not_founder" });
  assert.equal(harness.keyPackages().length, 2, "a group the server refused is dropped");
  driver.stop();
});

test("a late refusal of an earlier commit leaves the one being waited for alone", () => {
  const call = new Call();
  const [first, second] = call.seats;
  const fourth = call.newcomer("44", 1);
  call.announce(call.seats, 1, fourth, "42");
  assert.equal(first.driver.view().phase, "committing");
  call.announce(call.seats, 1, fourth, "43");
  call.accept(call.seats, call.submitted(second));
  call.assertShared(2);
  call.announce(call.seats, 2, call.newcomer("45", 2), "42");
  assert.equal(call.submitted(first).epoch, 2);
  assert.equal(first.driver.view().phase, "committing");
  call.refuse(first, "stale_epoch", 2);
  assert.equal(first.driver.view().phase, "committing");
  assert.equal(first.harness.takenBack, 0);
  call.accept(call.seats, call.submitted(first));
  call.assertShared(3);
  assert.equal(first.harness.keyPackages().length, 1);
  call.stop();
});

test("a refusal of the commit being waited for is never left alone", () => {
  for (const [reason, expected] of [
    ["stale_epoch", 2],
    ["stale_epoch", 0],
    ["stale_epoch", undefined],
    ["not_designated", 1],
    ["rate_limited", undefined],
  ] as const) {
    const call = new Call();
    const [first, second] = call.seats;
    const newcomer = call.newcomer("44", 1);
    call.announce(call.seats, 1, newcomer, "42");
    assert.equal(first.driver.view().phase, "committing");
    call.refuse(first, reason, expected);
    assert.equal(first.harness.takenBack, 1, `${reason} ${expected}`);
    assert.equal(first.driver.view().phase, "synced");
    call.announce(call.seats, 1, newcomer, "43");
    call.accept(call.seats, call.submitted(second));
    call.assertShared(2);
    assert.equal(first.harness.keyPackages().length, 1);
    call.stop();
  }
  for (const reason of ["invalid", "no_group", "unexpected_proposals", "welcome_mismatch"]) {
    const call = new Call();
    const [first] = call.seats;
    call.announce(call.seats, 1, call.newcomer("44", 1), "42");
    call.refuse(first, reason, 1);
    assert.equal(first.harness.keyPackages().length, 2, `${reason} forces a fresh session`);
    assert.equal(first.harness.sent.filter((entry) => entry.op === OP_FAILURE).length, 0, reason);
    call.stop();
  }
});

test("a member still on the state of its welcome reports the member who let it in when its commit is refused", () => {
  for (const reason of ["invalid", "unexpected_proposals"] as const) {
    const call = new Call();
    const [, second] = call.seats;
    call.announce(call.seats, 1, call.newcomer("44", 1), "43");
    assert.equal(second.driver.view().phase, "committing");
    call.refuse(second, reason, 1);
    const reports = second.harness.sent.filter((entry) => entry.op === OP_FAILURE);
    if (reason === "invalid") {
      assert.deepEqual(reports.map((entry) => entry.data), [{ group_id: GROUP_ID, epoch: 1 }]);
    } else {
      assert.equal(reports.length, 0);
    }
    assert.equal(second.harness.sent.at(-1)?.op, OP_KEY_PACKAGE);
    assert.equal(second.harness.keyPackages().length, 2);
    call.stop();
  }
});

test("a refusal that cannot concern a commit of its own blames nobody, even on the state of a welcome", () => {
  const call = new Call();
  const [, second] = call.seats;
  call.announce(call.seats, 1, call.newcomer("44", 1), "42");
  assert.notEqual(second.driver.view().phase, "committing");
  call.refuse(second, "invalid", 1);
  assert.equal(second.harness.sent.filter((entry) => entry.op === OP_FAILURE).length, 0);
  assert.equal(second.harness.sent.at(-1)?.op, OP_KEY_PACKAGE);
  assert.equal(second.harness.keyPackages().length, 2);
  call.stop();
});

test("a batch that cannot apply to the state of a welcome is reported and a member past it starts over quietly", () => {
  const call = new Call();
  const [first, second] = call.seats;
  const twice = call.newcomer("42", 1);
  call.announce([second], 1, twice, "42");
  const reports = second.harness.sent.filter((entry) => entry.op === OP_FAILURE);
  assert.deepEqual(reports.map((entry) => entry.data), [{ group_id: GROUP_ID, epoch: 1 }]);
  assert.equal(second.harness.keyPackages().length, 2);
  call.announce([first], 1, twice, "43");
  assert.equal(first.harness.sent.filter((entry) => entry.op === OP_FAILURE).length, 0);
  assert.equal(first.harness.keyPackages().length, 2);
  call.stop();
});

test("stage channels, a full group and leaving the channel stop the client with a French notice", () => {
  for (const [reason, notice] of [
    ["unsupported", MLS_NOTICES.stage],
    ["group_full", MLS_NOTICES.full],
    ["not_in_voice", MLS_NOTICES.left],
  ] as const) {
    const harness = new Harness();
    const { driver } = started(harness);
    driver.receive("VOICE_MLS_REJECTED", { channel_id: CHANNEL, op: OP_KEY_PACKAGE, reason });
    assert.equal(driver.view().phase, "unavailable");
    assert.equal(driver.view().detail, notice);
    driver.receive("VOICE_MLS_RESET", { channel_id: CHANNEL, to: "" });
    assert.equal(harness.keyPackages().length, 1);
    assert.equal(harness.pending().length, 0);
  }
});

test("a rate limited or unavailable server is retried later instead of in a loop", () => {
  const harness = new Harness();
  const { driver } = started(harness);
  driver.receive("VOICE_MLS_REJECTED", { channel_id: CHANNEL, op: OP_KEY_PACKAGE, reason: "rate_limited" });
  assert.equal(driver.view().phase, "resyncing");
  assert.equal(harness.keyPackages().length, 1);
  const [timer] = harness.pending();
  assert.equal(timer.ms, KEY_PACKAGE_REFILL_MS);
  harness.clock += KEY_PACKAGE_REFILL_MS;
  timer.run();
  assert.equal(harness.keyPackages().length, 2);
  assert.equal(driver.view().phase, "waiting");
  driver.stop();
  assert.equal(harness.pending().length, 0);
  const away = new Harness();
  const waiting = started(away);
  waiting.driver.receive("VOICE_MLS_REJECTED", { channel_id: CHANNEL, op: OP_KEY_PACKAGE, reason: "unavailable" });
  assert.deepEqual(away.pending().map((entry) => entry.ms), [RETRY_MS]);
  waiting.driver.stop();
});

test("repeated resets never spend more key packages than the server allows", () => {
  const harness = new Harness();
  const { driver } = started(harness);
  for (let round = 0; round < KEY_PACKAGE_BUDGET + 3; round += 1) {
    driver.receive("VOICE_MLS_RESET", { channel_id: CHANNEL, to: currentKey(driver) });
  }
  assert.equal(harness.keyPackages().length, KEY_PACKAGE_BUDGET);
  const timers = harness.pending();
  assert.equal(timers.length, 1);
  assert.equal(timers[0].ms, KEY_PACKAGE_REFILL_MS);
  harness.clock += KEY_PACKAGE_REFILL_MS;
  timers[0].run();
  assert.equal(harness.keyPackages().length, KEY_PACKAGE_BUDGET + 1);
  driver.receive("VOICE_MLS_RESET", { channel_id: CHANNEL, to: currentKey(driver) });
  assert.equal(harness.keyPackages().length, KEY_PACKAGE_BUDGET + 1);
  assert.equal(harness.pending().length, 1);
  driver.stop();
});

test("an offline gateway is reported and a crashed module withdraws before it tries again", () => {
  const harness = new Harness();
  harness.online = false;
  const { driver, key } = started(harness);
  assert.equal(driver.view().detail, MLS_NOTICES.offline);
  driver.stop();
  const broken = new Harness();
  const failing = (): MlsReply => {
    throw new WebAssembly.RuntimeError("unreachable");
  };
  broken.open = (userId) => {
    const engine = VoiceMls.open(userId);
    assert.ok(engine !== undefined);
    return Object.assign(engine, { create: failing });
  };
  const crashed = started(broken);
  crashed.driver.receive("VOICE_MLS_CREATE", { channel_id: CHANNEL, to: crashed.key, group_id: GROUP_ID });
  assert.equal(crashed.driver.view().phase, "unavailable");
  assert.equal(crashed.driver.view().detail, MLS_NOTICES.crashed);
  assert.equal(crashed.driver.view().retrying, true);
  assert.equal(broken.sent.at(-1)?.op, OP_WITHDRAW);
  assert.deepEqual(broken.pending().map((timer) => timer.ms), [RETRY_MS]);
  crashed.driver.stop();
  const refused = new Harness();
  refused.open = () => undefined;
  const lonely = new MlsDriver(refused.link(), CHANNEL, "42");
  lonely.start();
  assert.equal(lonely.view().detail, MLS_NOTICES.session);
  assert.equal(refused.keyPackages().length, 0);
  assert.ok(key.length > 0);
});

test("the authenticator is shown short and grouped for a by-ear check", () => {
  assert.equal(shortAuthenticator("408135093025ae9130218a3307d7ff75"), "4081 3509 3025 ae91");
  assert.equal(shortAuthenticator(null), null);
  assert.equal(shortAuthenticator("abc"), null);
});

test("the client loads the module only once in voice and shows its state only in developer mode", () => {
  const addons = readFileSync(new URL("../src/lib/voiceAddons.ts", import.meta.url), "utf8");
  assert.match(addons, /import\("\.\/voiceMls"\)\.then\(\(mls\) => mls\.startMls\(connection\.cipher\)\)/);
  const loader = readFileSync(new URL("../src/lib/voiceMls.ts", import.meta.url), "utf8");
  assert.match(loader, /fetch\(new URL\("\.\/mls\/rcord_mls_wasm_bg\.wasm", import\.meta\.url\)\)/);
  assert.match(loader, /initSync\(\{ module: await WebAssembly\.compile/);
  assert.match(loader, /presence\.bot !== true/);
  const tab = readFileSync(new URL("../src/components/VoiceConnectionTab.svelte", import.meta.url), "utf8");
  assert.match(tab, /\{#if \$display\.developer && \$app\.voice\.connected\}\s*<VoiceMlsStatus \/>/);
  const store = readFileSync(new URL("../src/lib/store.ts", import.meta.url), "utf8");
  assert.doesNotMatch(store, /voiceMls|rcord_mls_wasm/);
});

test("the settings sidebar keeps its content height and phone channel rows keep their names readable", () => {
  const shell = readFileSync(new URL("../src/components/SettingsShell.svelte", import.meta.url), "utf8");
  assert.match(shell, /\.sidebar-inner \{\s*display: flex;\s*flex-direction: column;\s*align-self: flex-start;/);
  const list = readFileSync(new URL("../src/components/ChannelList.svelte", import.meta.url), "utf8");
  const phone = list.slice(list.lastIndexOf("@media (max-width: 767px)"));
  assert.match(phone, /\.row \.grip:not\(:focus-visible\):not\(\[aria-pressed="true"\]\) \{\s*position: absolute;\s*left: 0;\s*opacity: 0;\s*pointer-events: none;\s*\}/);
  assert.match(list, /\.row:hover \.grip,\s*\.grip:focus-visible,\s*\.grip\[aria-pressed="true"\] \{\s*opacity: 1;/);
  assert.match(phone, /\.row:has\(\.gear\[data-testid="channel-edit"\]\) \.timer\[data-testid="voice-timer"\] \{\s*display: none;\s*\}/);
  assert.doesNotMatch(list.slice(0, list.lastIndexOf("@media (max-width: 767px)")), /\.timer\[data-testid="voice-timer"\] \{\s*display: none;/);
});
