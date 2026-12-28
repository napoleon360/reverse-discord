import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { get } from "svelte/store";
import { EMPTY, own, revokedEvent, settle, until } from "./support/modTab.ts";
import type { Surfaces } from "./support/modTab.ts";
import { archiveOf, onDevice } from "./support/pluginPage.ts";
import type { Device, PluginPage } from "./support/pluginPage.ts";

const CLOCK = "test.horloge";
const REVOKED = "Révoqué par l'administration de l'instance : Vole les jetons";

async function readToTheEnd(reads: Promise<ArrayBuffer>[]): Promise<void> {
  for (let read = 0; read < reads.length; ) {
    read = reads.length;
    await Promise.all(reads);
    await settle();
  }
}

async function whileReading(begin: () => void, meanwhile: () => Promise<void> | void, released: (read: Promise<void>) => Promise<void>): Promise<void> {
  const digest = crypto.subtle.digest.bind(crypto.subtle);
  let release: () => void = () => undefined;
  const gate = new Promise<void>((done) => {
    release = done;
  });
  const reads: Promise<ArrayBuffer>[] = [];
  const held = mock.method(crypto.subtle, "digest", (...args: Parameters<typeof digest>) => {
    const read = gate.then(() => digest(...args));
    reads.push(read);
    return read;
  });
  try {
    begin();
    await settle();
    assert.equal(reads.length, 1, "the archive is still being read");
    await meanwhile();
    await settle();
    release();
    await released(readToTheEnd(reads));
  } finally {
    release();
    held.mock.restore();
  }
}

async function neverFramed(page: PluginPage, what: string, read: Promise<void> = Promise.resolve()): Promise<void> {
  let reading = true;
  void read.then(() => (reading = false));
  for (let left = 300; left > 0; left -= reading ? 0 : 1) {
    await new Promise((next) => setImmediate(next));
    assert.deepEqual(page.frames(), [], what);
  }
}

async function shownAs(page: PluginPage): Promise<string | undefined> {
  const surfaces = await page.modules.load<Surfaces>("plugins/surfaces");
  return get(surfaces.pluginHealth)[CLOCK]?.watch;
}

async function running(device: Device): Promise<PluginPage> {
  const page = await device.newTab().visit({ navigation: "navigate" });
  assert.deepEqual(page.frames(), [CLOCK]);
  page.frame(CLOCK).say('m{"ready":1}');
  await settle();
  return page;
}

function digestOf(device: Device): string {
  return device.disk.rows(own("rcord-plugins"), "plugins")[0].sha256 as string;
}

async function update(page: PluginPage): Promise<() => Promise<void>> {
  const { bytes, sha256 } = await archiveOf(CLOCK, "Horloge", "2.0.0");
  const [current] = page.store.storedPlugins();
  return () => page.store.savePlugin({ ...current, version: "2.0.0", sha256, size: bytes.byteLength, updatedAt: 2 }, new Uint8Array(bytes));
}

function versionShown(page: PluginPage): string | undefined {
  const [frame] = page.hosts();
  frame.dispatchEvent(new Event("load"));
  return /"version":"([^"]+)"/.exec(frame.contentWindow?.posted[0] ?? "")?.[1];
}

test("a plugin that restarts after an error never comes back once it is revoked, switched off or removed, however slowly its archive is read", async () => {
  const endings: Record<string, { act: (page: PluginPage, sha256: string) => Promise<void> | void; status: [string, string | null] | undefined }> = {
    revoked: {
      act: (page, sha256) => page.modules.panels.relayDispatch("MOD_REVOKED", revokedEvent("plugin", sha256)),
      status: ["quarantined", REVOKED],
    },
    "switched off": {
      act: async (page) => {
        await page.store.setStatus(CLOCK, "paused", null);
        await page.runtime.syncPlugins(true);
      },
      status: ["paused", null],
    },
    removed: {
      act: async (page) => {
        await page.store.deletePlugin(CLOCK);
        await page.runtime.syncPlugins(true);
      },
      status: undefined,
    },
  };
  for (const [ending, { act, status }] of Object.entries(endings)) {
    await onDevice([CLOCK], async (device) => {
      const page = await running(device);
      const sha256 = digestOf(device);
      await whileReading(
        () => page.frame(CLOCK).say("cboum"),
        () => act(page, sha256),
        (read) => neverFramed(page, ending, read),
      );
      assert.deepEqual(device.status()[CLOCK], status, ending);
      assert.equal(await shownAs(page), "stopped", ending);
    });
  }
});

test("a revocation that arrives while a plugin is being read stops it before its frame exists", async () => {
  await onDevice([CLOCK], async (device) => {
    const page = await running(device);
    page.runtime.stopAllPlugins();
    await whileReading(
      () => void page.runtime.syncPlugins(true),
      () => page.modules.panels.relayDispatch("MOD_REVOKED", revokedEvent("plugin", digestOf(device))),
      (read) => neverFramed(page, "revoked", read),
    );
    assert.deepEqual(device.status()[CLOCK], ["quarantined", REVOKED]);
    assert.equal(await shownAs(page), "stopped");
  });
});

test("a plugin stopped for misbehaving does not come back through a synchronisation already under way", async () => {
  await onDevice([CLOCK], async (device) => {
    const page = await running(device);
    void page.runtime.syncPlugins(true);
    page.frame(CLOCK).say("s70000");
    await neverFramed(page, "stopped");
    assert.deepEqual(device.status()[CLOCK], ["quarantined", "rcord l'a arrêté : il a envoyé un message de plus de 64 Ko."]);
    assert.equal(await shownAs(page), "stopped");
  });
});

test("a plugin being read when another account signs in waits for that account's own check", async () => {
  await onDevice([CLOCK], async (device) => {
    const page = await running(device);
    await whileReading(
      () => page.frame(CLOCK).say("cboum"),
      async () => {
        page.modules.reply = "unreachable";
        page.modules.signOut();
        await settle();
        const { version, stores } = device.disk.databases.get(own("rcord-plugins"))!;
        device.disk.databases.set(own("rcord-plugins", "8"), { version, stores });
        page.modules.signIn("8");
      },
      (read) => neverFramed(page, "unchecked account", read),
    );
    assert.equal(page.modules.watch.modsVerified(), false);
    assert.equal(await shownAs(page), "unchecked");
    page.modules.reply = { status: 200, body: EMPTY };
    await page.modules.watch.checkMods();
    await until(() => page.frames().length > 0);
    assert.deepEqual(page.frames(), [CLOCK], "it starts once this account is checked");
  });
});

test("a plugin updated while its previous version restarts runs once, in the new version", async () => {
  await onDevice([CLOCK], async (device) => {
    const page = await running(device);
    const save = await update(page);
    await whileReading(
      () => page.frame(CLOCK).say("cboum"),
      async () => {
        await save();
        void page.runtime.syncPlugins(true);
      },
      (read) => read,
    );
    await until(() => page.frames().length > 0);
    await settle();
    assert.deepEqual(page.frames(), [CLOCK]);
    assert.equal(versionShown(page), "2.0.0");
    assert.deepEqual(device.status()[CLOCK], ["active", null]);
  });
});

test("a plugin that fails while its update is being saved is not called damaged, and the new version starts", async () => {
  await onDevice([CLOCK], async (device) => {
    const page = await running(device);
    const save = await update(page);
    const saving = save();
    page.frame(CLOCK).say("cboum");
    await saving;
    await settle();
    await page.runtime.syncPlugins(true);
    await settle();
    assert.deepEqual(device.status()[CLOCK], ["active", null]);
    assert.deepEqual(page.frames(), [CLOCK]);
    assert.equal(versionShown(page), "2.0.0");
  });
});
