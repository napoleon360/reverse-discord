import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { FakeDisk, mountIndexedDb } from "./support/indexedDb.ts";
import { PLAINTEXT_MAX_CHARS, associatedData, decodeBase64url, deriveConversationKey, encodeBase64url, generateIdentity, sealText } from "../src/lib/e2ee.ts";
import { until } from "./support/modTab.ts";
import { moduleOf } from "./support/modules.ts";
import { SecretApp, received } from "./support/secretApp.ts";
import { FakeServer, person, publishedKey } from "./support/secretServer.ts";
import type { Clock, Person } from "./support/secretServer.ts";
import { Browser, mismatched } from "./support/secretTab.ts";
import type { SecretTab } from "./support/secretTab.ts";

const START = 1_800_000_000_000;

type Scene = { server: FakeServer; clock: Clock; alice: Person; from: SecretTab; bob: SecretApp };

async function scene(run: (at: Scene) => Promise<void>): Promise<void> {
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: START });
  try {
    const server = new FakeServer();
    const clock = { now: START };
    const alice = await person("2001");
    server.keys.set("2001", publishedKey(alice));
    const from = await new Browser(server, alice, clock).tab();
    await from.setUp();
    const bob = await new SecretApp(server, "2002", "2001").open();
    assert.equal(await bob.secret.provisionIdentity(), "ready");
    await run({ server, clock, alice, from, bob });
  } finally {
    mock.timers.reset();
  }
}

function kept(app: SecretApp): unknown[] {
  return app.disk.rows("rcord-e2ee-v3", "opened").map((row) => (row.value as { text: string }).text);
}

test("a message this device cannot record says why, retries by itself and opens once there is room", async () => {
  await scene(async ({ from, bob }) => {
    const message = received(await from.send(bob.owner(), "gardé"));
    const next = received(await from.send(bob.owner(), "suivant"));
    bob.front();
    bob.disk.refuseCommit = (stores) => stores.includes("opened");
    await bob.secret.decryptMessages(bob.channel, [message]);
    assert.equal(bob.shown(message), bob.secret.UNSAVED);
    assert.match(bob.secret.UNSAVED, /Libérez de l'espace de stockage/);
    assert.deepEqual(kept(bob), []);
    const tried = bob.disk.steps;
    await bob.secret.decryptMessages(bob.channel, [message]);
    assert.equal(bob.disk.steps, tried, "a new event does not start another attempt at once");
    mock.timers.tick(5_000);
    await until(() => bob.disk.steps > tried + 6);
    assert.equal(bob.shown(message), bob.secret.UNSAVED, "still refused, still explained");
    bob.disk.refuseCommit = null;
    mock.timers.tick(9_999);
    assert.deepEqual(kept(bob), [], "the second attempt waits longer");
    mock.timers.tick(1);
    await until(() => bob.shown(message) === "gardé");
    assert.equal(bob.shown(message), "gardé");
    await bob.secret.decryptMessages(bob.channel, [message, next]);
    assert.equal(bob.shown(next), "suivant");
    assert.deepEqual(kept(bob).sort(), ["gardé", "suivant"]);
  });
});

test("a message that arrives while the server does not answer opens as soon as the connection is back", async () => {
  await scene(async ({ from, bob }) => {
    const message = received(await from.send(bob.owner(), "pendant la coupure"));
    bob.front();
    bob.trouble = () => "unreachable";
    await bob.secret.decryptMessages(bob.channel, [message]);
    assert.equal(bob.shown(message), bob.secret.WAITING, "the message waits, it is not declared unreadable");
    bob.event("RESUMED");
    await until(() => false);
    assert.equal(bob.shown(message), bob.secret.WAITING);
    bob.trouble = () => null;
    bob.event("RESUMED");
    await until(() => bob.shown(message) === "pendant la coupure");
    assert.equal(bob.shown(message), "pendant la coupure");
  });
});

test("a device the server would not check at startup keeps its history and opens the rest by itself", async () => {
  await scene(async ({ server, from, bob }) => {
    const read = received(await from.send(bob.owner(), "déjà lu"));
    bob.front();
    await bob.secret.decryptMessages(bob.channel, [read]);
    const fresh = received(await from.send(bob.owner(), "arrivé pendant la panne"));
    for (const [path, trouble] of [["/e2ee-devices", 429], ["/e2ee-devices", "unreachable"], ["/e2ee-devices", 503]] as [string, 429 | 503 | "unreachable"][]) {
      const back = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
      back.trouble = (_, asked) => (asked.includes(path) ? trouble : null);
      await back.secret.decryptMessages(back.channel, [read, fresh]);
      assert.equal(get(back.secret.secretState).status, "error");
      assert.equal(back.shown(read), "déjà lu", "the history stays readable while the server does not answer");
      assert.equal(back.shown(fresh), back.secret.WAITING, `never said to be encrypted for another device (${trouble})`);
      back.trouble = () => null;
      mock.timers.tick(5_000);
      await until(() => back.shown(fresh) === "arrivé pendant la panne");
      assert.equal(back.shown(fresh), "arrivé pendant la panne");
      assert.equal(get(back.secret.secretState).status, "ready", "and the conversation can be written in again");
    }
  });
});

test("messages wait when the account keys cannot be read at startup, then open after the reconnection", async () => {
  await scene(async ({ server, from, bob }) => {
    const message = received(await from.send(bob.owner(), "au démarrage"));
    const back = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    const asked: string[] = [];
    back.trouble = (_, path) => {
      asked.push(path);
      return "unreachable";
    };
    await back.secret.decryptMessages(back.channel, [message]);
    assert.equal(back.shown(message), back.secret.WAITING);
    const tried = asked.length;
    for (let index = 0; index < 20; index += 1) {
      await back.secret.decryptMessages(back.channel, [message]);
    }
    assert.equal(asked.length, tried, "a page that redraws does not ask the server again");
    back.trouble = () => null;
    back.event("READY");
    await until(() => back.shown(message) === "au démarrage");
    assert.equal(back.shown(message), "au démarrage");
  });
});

test("a conversation opened while the device is still being checked shows its messages without being reopened", async () => {
  await scene(async ({ server, from, bob }) => {
    const message = received(await from.send(bob.owner(), "arrivé avant l'ouverture"));
    const back = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    const early: Promise<void>[] = [];
    back.trouble = (_, path) => {
      if (path.includes("/e2ee-devices") && early.length === 0) {
        early.push(back.secret.decryptMessages(back.channel, [message]));
      }
      return null;
    };
    assert.equal(await back.secret.provisionIdentity(), "ready");
    assert.equal(early.length, 1);
    await Promise.all(early);
    await until(() => back.shown(message) === "arrivé avant l'ouverture");
    assert.equal(back.shown(message), "arrivé avant l'ouverture");
  });
});

test("a message in the first format opens up to the length every client may send, and no further", async () => {
  await scene(async ({ server, bob }) => {
    const writer = await generateIdentity(true);
    const known = server.keys.get("2001");
    assert.ok(known !== undefined);
    server.keys.set("2001", { ...known, public_key_jwk: writer.publicJwk, key_id: writer.keyId });
    const key = await deriveConversationKey(writer.privateKey, writer.publicJwk, bob.owner().identityJwk, bob.channel.id);
    const aad = associatedData(bob.channel.id, "2001", writer.keyId);
    const longest = "é".repeat(PLAINTEXT_MAX_CHARS);
    const allowed = await sealText(key, longest, aad, writer.keyId);
    const iv = globalThis.crypto.getRandomValues(new Uint8Array(decodeBase64url(allowed.nonce)?.length ?? 0));
    const bytes = await globalThis.crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: aad }, key, new TextEncoder().encode(`${longest}é`));
    const refused = { ciphertext: encodeBase64url(new Uint8Array(bytes)), nonce: encodeBase64url(iv), sender_key_id: writer.keyId };
    const [short, long] = [allowed, refused].map((encrypted, index) => ({
      id: String(BigInt(6_000_000 + index) << 22n), dm_id: bob.channel.id, author_id: "2001", content: "", edited: false, encrypted,
    })) as unknown as Parameters<typeof bob.secret.decryptMessages>[1];
    const back = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    assert.equal(await back.secret.provisionIdentity(), "ready");
    await back.secret.decryptMessages(back.channel, [short, long]);
    assert.equal(back.shown(short) === longest, true, "the longest allowed text opens");
    assert.equal(back.shown(long), null, "a longer one is shown as unreadable");
  });
});

class QuietUpload {
  static sent = 0;
  static aborted = 0;
  readonly upload: { onprogress: unknown } = { onprogress: null };
  status = 0;
  responseText = "";
  onload: () => void = () => undefined;

  open(): void {
    this.status = 0;
  }

  setRequestHeader(): void {
    this.status = 0;
  }

  abort(): void {
    QuietUpload.aborted += 1;
  }

  send(): void {
    QuietUpload.sent += 1;
    this.status = 200;
    this.responseText = JSON.stringify({ id: "7001", filename: "encrypted.bin", content_type: "application/octet-stream", size_bytes: 20, encrypted: true });
    queueMicrotask(() => this.onload());
  }
}

test("a file shared before the conversation was ever opened leaves with its key, or does not leave", async () => {
  await scene(async ({ server, bob }) => {
    Object.defineProperty(globalThis, "XMLHttpRequest", { configurable: true, value: QuietUpload });
    const file = new File([new Uint8Array([1, 2, 3, 4])], "clip.webm", { type: "video/webm" });
    const early = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    const { attachment } = await early.secret.startSecretUpload(early.channel, file, () => undefined).done;
    const refused = await early.secret.sendSecretMessage(early.channel, "", {}, [attachment?.id ?? ""]);
    assert.match(String(refused), /n'est plus disponible sur cet appareil/);
    assert.equal(early.delivered.length, 0, "no message goes without the key of its file");

    const back = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    const { shareClip } = await moduleOf<typeof import("../src/lib/clips/share.ts")>("clips/share", back.tab);
    const target = { kind: "secret" as const, id: back.channel.id, name: "compte2001", place: null };
    await shareClip({ blob: file, name: "clip.webm", title: "", comment: "" }, target, () => null, async () => null, () => undefined).done;
    assert.equal(back.delivered.length, 1);
    assert.deepEqual(get(back.secret.secretFiles)[back.delivered[0]?.id ?? ""]?.map((entry) => [entry.id, entry.name, entry.type]), [["7001", "clip.webm", "video/webm"]]);

    const locked = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    locked.trouble = (_, path) => (path.includes("/e2ee-devices") ? 503 : null);
    const sharing = await moduleOf<typeof import("../src/lib/clips/share.ts")>("clips/share", locked.tab);
    const before = QuietUpload.sent;
    await assert.rejects(sharing.shareClip({ blob: file, name: "clip.webm", title: "", comment: "" }, target, () => null, async () => null, () => undefined).done, /ouvrez cette conversation secrète/);
    assert.equal(QuietUpload.sent, before, "nothing is uploaded while the keys are not ready");
  });
});

test("a clip refused or cancelled once its file is uploaded is not posted, and its file is deleted from the server", async () => {
  await scene(async ({ server, bob }) => {
    Object.defineProperty(globalThis, "XMLHttpRequest", { configurable: true, value: QuietUpload });
    const back = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    const asked: string[] = [];
    back.trouble = (method, path) => {
      if (path.startsWith("/uploads/") || path.endsWith("/messages")) {
        asked.push(`${method} ${path}`);
      }
      return null;
    };
    const ordinary = { ...back.channel, id: "7100", is_encrypted: undefined };
    back.store.app.update((state) => ({ ...state, dms: [back.channel, ordinary] }));
    const { shareClip } = await moduleOf<typeof import("../src/lib/clips/share.ts")>("clips/share", back.tab);
    const clip = { blob: new Blob([new Uint8Array([1, 2, 3, 4])], { type: "video/webm" }), name: "clip.webm", title: "", comment: "" };
    for (const kind of ["channel", "dm", "secret"] as const) {
      const target = { kind, id: kind === "dm" ? ordinary.id : back.channel.id, name: "cible", place: null };
      const before = QuietUpload.sent;
      const permit = (): string | null => (QuietUpload.sent > before ? "Un accord vient d'être retiré." : null);
      await assert.rejects(shareClip(clip, target, permit, async () => permit(), () => undefined).done, /accord vient d'être retiré/);
      assert.equal(QuietUpload.sent, before + 1);
      let questions = 0;
      const cancelled = shareClip(
        clip,
        target,
        () => null,
        async () => {
          questions += 1;
          if (questions === 2) {
            cancelled.abort();
          }
          return null;
        },
        () => undefined,
      );
      await assert.rejects(cancelled.done, /Envoi annulé/);
      assert.equal(QuietUpload.sent, before + 2);
      const early = shareClip(clip, target, () => null, async () => null, () => undefined);
      early.abort();
      await assert.rejects(early.done, /Envoi annulé/);
      await assert.rejects(shareClip(clip, target, () => null, async () => "Le serveur ne répond pas.", () => undefined).done, /ne répond pas/);
      assert.equal(QuietUpload.sent, before + 2, "nothing is uploaded once cancelled, or while the server is silent");
    }
    assert.deepEqual([...new Set(asked)], ["DELETE /uploads/7001"]);
    assert.equal(asked.length, 6);
  });
});

test("a device that could not be created yet does not judge the messages it receives", async () => {
  await scene(async ({ server, from, bob }) => {
    const message = received(await from.send(bob.owner(), "pour l'autre appareil"));
    const back = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    back.disk.databases.get("rcord-e2ee-v3")?.stores.get("devices")?.rows.clear();
    back.trouble = (_, path) => (path.includes("/e2ee-devices") ? 503 : null);
    await back.secret.decryptMessages(back.channel, [message]);
    assert.equal(back.shown(message), back.secret.WAITING);
    back.trouble = () => null;
    mock.timers.tick(5_000);
    await until(() => ![undefined, back.secret.WAITING].includes(back.shown(message) ?? undefined));
    assert.match(back.shown(message) ?? "", /pas été chiffré pour cet appareil|antérieurs à cet appareil/, "only said once the device is really set up");
  });
});

test("a conversation blocked by a failed check can be written in again after the reconnection", async () => {
  await scene(async ({ server, bob }) => {
    const back = await new SecretApp(server, "2002", "2001", bob.disk.copy()).open();
    back.trouble = () => 503;
    assert.equal(await back.secret.prepareIdentity(), "error");
    back.trouble = () => null;
    back.event("RESUMED");
    await until(() => get(back.secret.secretState).status !== "error");
    assert.equal(get(back.secret.secretState).status, "ready");
    assert.equal(await back.secret.sendSecretMessage(back.channel, "de retour"), true);
    back.trouble = () => 503;
    back.secret.secretState.update((state) => ({ ...state, status: "error" }));
    assert.match(String(await back.secret.sendSecretMessage(back.channel, "encore en panne")), /indisponible sur cet appareil/);
    back.trouble = () => null;
    assert.equal(await back.secret.sendSecretMessage(back.channel, "sans recharger"), true, "a new try checks the device again");
  });
});

test("a device list this device cannot record is explained and retried like a message", async () => {
  await scene(async ({ from, bob }) => {
    const message = received(await from.send(bob.owner(), "nouvel appareil"));
    bob.front();
    bob.disk.refuseCommit = (stores) => stores.includes("floors");
    await bob.secret.decryptMessages(bob.channel, [message]);
    assert.equal(bob.shown(message), bob.secret.UNSAVED);
    bob.disk.refuseCommit = null;
    mock.timers.tick(5_000);
    await until(() => bob.shown(message) === "nouvel appareil");
    assert.equal(bob.shown(message), "nouvel appareil");
  });
});

test("a message deleted while it waits for room is never opened", async () => {
  await scene(async ({ from, bob }) => {
    const message = received(await from.send(bob.owner(), "à oublier"));
    bob.front();
    bob.disk.refuseCommit = (stores) => stores.includes("opened");
    await bob.secret.decryptMessages(bob.channel, [message]);
    bob.disk.refuseCommit = null;
    bob.event("DM_MESSAGE_DELETE", { id: message.id });
    bob.event("READY");
    mock.timers.tick(600_000);
    await until(() => false);
    assert.equal(bob.shown(message), undefined);
    assert.deepEqual(kept(bob), []);
  });
});

test("a send whose answer is lost keeps its text for when the message comes back", async () => {
  await scene(async ({ bob }) => {
    bob.front();
    bob.trouble = (method, path) => (method === "POST" && path.startsWith("/dms/") ? "lost reply" : null);
    assert.equal(await bob.secret.sendSecretMessage(bob.channel, "peut-être parti"), bob.secret.SENT_UNSURE);
    bob.trouble = () => null;
    assert.equal(bob.delivered.length, 1);
    await bob.secret.decryptMessages(bob.channel, bob.delivered);
    assert.equal(bob.shown(bob.delivered[0]), "peut-être parti");
    assert.deepEqual(kept(bob), ["peut-être parti"], "one copy, under the message it belongs to");
  });
});

test("a send the server refuses leaves no text behind, and a stored one is kept once", async () => {
  await scene(async ({ bob }) => {
    bob.front();
    for (const [status, texts] of [[403, []], [502, ["essai 502"]]] as [number, string[]][]) {
      bob.trouble = (method, path) => (method === "POST" && path.startsWith("/dms/") ? status : null);
      assert.equal(typeof (await bob.secret.sendSecretMessage(bob.channel, `essai ${status}`)), "string");
      await until(() => kept(bob).length === texts.length);
      assert.deepEqual(kept(bob), texts);
    }
    bob.trouble = () => null;
    assert.equal(await bob.secret.sendSecretMessage(bob.channel, "arrivé"), true);
    assert.deepEqual(kept(bob).sort(), ["arrivé", "essai 502"]);
    assert.equal(bob.shown(bob.delivered[0]), "arrivé");
  });
});

test("several low stock events in a row never publish a key whose private half is lost", async () => {
  await scene(async ({ server, clock, bob }) => {
    bob.front();
    const deviceId = get(bob.secret.secretState).deviceId ?? "";
    const stock = server.devices.get("2002")?.get(deviceId);
    stock?.opks.splice(0, 21);
    const uploads: number[] = [];
    bob.trouble = (method, path) => {
      if (method === "PUT" && path.endsWith("/prekeys")) {
        uploads.push(stock?.opks.length ?? 0);
      }
      return null;
    };
    for (let index = 0; index < 4; index += 1) {
      bob.event("E2EE_PREKEYS_LOW", { device_id: deviceId, remaining: 9 - index });
    }
    await until(() => uploads.length > 0 && stock?.opks.length === 30 && bob.disk.commits.length > 0);
    await until(() => false);
    assert.deepEqual(uploads, [9], "one refill answers every event");
    const browser = new Browser(server, bob.owner(), clock, bob.disk);
    assert.equal(mismatched(browser), 0);
  });
});

test("an identity the device cannot keep is never published", async () => {
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: START });
  try {
    const server = new FakeServer();
    const bob = await new SecretApp(server, "2002", "2001").open();
    bob.disk.refuseCommit = (stores) => stores.includes("identities");
    assert.equal(await bob.secret.createIdentity(null), "error");
    assert.match(get(bob.secret.secretState).error ?? "", /espace de stockage de cet appareil est plein/);
    assert.equal(server.keys.size, 0, "no public key without its private half");
    bob.disk.refuseCommit = null;
    assert.equal(await bob.secret.createIdentity(null), "ready");
    assert.equal(server.keys.size, 1);
    assert.equal(bob.disk.commits.find((entry) => entry.stores.includes("identities"))?.durability, "strict");
  } finally {
    mock.timers.reset();
  }
});

test("restoring a backup writes each list whole or not at all, and never lowers a newer decision", async () => {
  const disk = new FakeDisk();
  mountIndexedDb(disk);
  const vault = await moduleOf<typeof import("../src/lib/e2eeVault.ts")>("e2eeVault", "vault");
  const keys = await Promise.all(["3001", "3002", "3003"].map((id) => person(id)));
  const peers = keys.map((entry, index) => ({ peer: entry.userId, keyId: entry.identityKeyId, publicJwk: entry.identityJwk, seenAt: index + 1 }));
  const trust = keys.map((entry) => ({ peer: entry.userId, keyId: entry.identityKeyId, verified: true, decidedAt: 100 }));
  disk.refusePut = (_, row) => row.peer === "3003";
  await assert.rejects(vault.importPeerKeys("2002", peers), /plein/);
  await assert.rejects(vault.importTrust("2002", trust), /plein/);
  await assert.rejects(vault.trustPeerKey("2002", "3003", { keyId: "k", verified: true }), /plein/);
  assert.deepEqual([disk.rows("rcord-e2ee", "peers"), disk.rows("rcord-e2ee-trust", "trust")], [[], []]);
  disk.refusePut = null;
  await vault.trustPeerKey("2002", "3001", { keyId: "plus récente", verified: false });
  await vault.importPeerKeys("2002", peers);
  assert.equal(await vault.importTrust("2002", trust), 2, "the newer local decision is kept");
  assert.equal((await vault.peerTrust("2002", "3001"))?.keyId, "plus récente");
  assert.equal((await vault.peerTrust("2002", "3002"))?.verified, true);
  assert.equal((await vault.allPeerKeys("2002")).length, 3);
});
