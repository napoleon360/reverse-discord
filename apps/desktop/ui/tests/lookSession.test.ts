import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { SERVER, Tab, own, scene, settle, until } from "./support/modTab.ts";
import { storageEvent } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import { blockModule } from "./support/modules.ts";

type Accounts = typeof import("../src/lib/accounts.ts");

type Held = { tab: Tab; page: FakePage; sockets: () => number; users: (string | undefined)[]; release: () => Promise<void> };

function person(id: string): never {
  return { id, username: `compte${id}`, display_name: null, avatar_url: null } as never;
}

async function openTab(page: FakePage): Promise<{ tab: Tab; sockets: () => number; users: (string | undefined)[] }> {
  let sockets = 0;
  class Socket extends EventTarget {
    constructor() {
      super();
      sockets += 1;
    }

    close(): void {
      this.dispatchEvent(new Event("close"));
    }
  }
  Object.defineProperty(globalThis, "WebSocket", { configurable: true, value: Socket });
  page.local.removeItem("rcord.looks");
  const tab = await new Tab(page).open();
  tab.listen();
  const users: (string | undefined)[] = [];
  tab.store.app.subscribe((state) => users.push(state.user?.id));
  return { tab, sockets: () => sockets, users };
}

async function waiting(run: (held: Held) => Promise<void>): Promise<void> {
  await scene(async (page) => {
    page.local.setItem("rcord.customCss.compiled", ":root{--libre:1}");
    const { tab, sockets, users } = await openTab(page);
    const real = indexedDB.open.bind(indexedDB);
    let free: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => (free = resolve));
    indexedDB.open = ((name: string, version?: number) => {
      const held = {} as Record<string, unknown>;
      void gate.then(() => {
        const request = real(name, version) as unknown as Record<string, unknown>;
        for (const event of ["onsuccess", "onerror", "onupgradeneeded"]) {
          request[event] = () => {
            Object.assign(held, { result: request.result, error: request.error, transaction: request.transaction });
            (held[event] as (event: unknown) => void)?.({});
          };
        }
      });
      return held;
    }) as unknown as typeof indexedDB.open;
    const release = async (): Promise<void> => {
      free();
      for (let turn = 0; turn < 30; turn += 1) {
        await settle();
      }
    };
    await run({ tab, page, sockets, users, release });
  });
}

function begin(tab: Tab, id: string): Promise<void> {
  tab.api.configure({ token: `jeton de ${id}` });
  return tab.store.startSession(`jeton de ${id}`, person(id)).catch(() => undefined);
}

async function opened(tab: Tab, id: string): Promise<void> {
  await until(() => get(tab.store.app).user !== null);
  await settle();
  assert.equal(get(tab.store.app).user?.id, id);
}

function closed({ tab, page, sockets, users }: Held, error: string | null): void {
  const state = get(tab.store.app);
  assert.deepEqual([state.user, state.token, state.error], [null, null, error]);
  assert.deepEqual([tab.api.getToken(), page.local.getItem("rcord.token"), sockets()], [null, null, 0], "nothing is opened with the former session");
  assert.equal(tab.look.lookOwner(), null, "the sign-in screen keeps the default look");
  assert.deepEqual([...new Set(users)], [undefined], "the account never shows");
}

test("while its look is prepared, a session says that it is opening, then opens once", async () => {
  await waiting(async (held) => {
    void begin(held.tab, "7");
    await settle();
    assert.deepEqual([get(held.tab.store.app).user, get(held.tab.store.app).token], [null, "jeton de 7"]);
    await held.release();
    await opened(held.tab, "7");
    assert.equal(held.sockets(), 1);
    assert.equal(held.tab.look.readOwn("rcord.customCss.compiled"), ":root{--libre:1}");
  });
});

test("a session refused while its look is prepared is not opened again afterwards", async () => {
  await waiting(async (held) => {
    void begin(held.tab, "7");
    await settle();
    held.tab.store.dropSession("Session expirée, reconnectez-vous");
    await held.release();
    closed(held, "Session expirée, reconnectez-vous");
  });
});

test("a session left in another tab while its look is prepared here is not opened again", async () => {
  await waiting(async (held) => {
    void begin(held.tab, "7");
    await settle();
    held.page.local.removeItem("rcord.token");
    await held.release();
    closed(held, "Session expirée, reconnectez-vous");
  });
  await waiting(async (held) => {
    void begin(held.tab, "7");
    await settle();
    held.page.local.setItem("rcord.signOuts", "7");
    held.page.window.dispatchEvent(storageEvent("rcord.signOuts"));
    await held.release();
    closed(held, null);
  });
});

test("a session waiting for its look gives way to the one opened after it, and to the address the person moved to", async () => {
  await waiting(async (held) => {
    void begin(held.tab, "7");
    await settle();
    void begin(held.tab, "8");
    await held.release();
    await opened(held.tab, "8");
    assert.deepEqual([held.tab.api.getToken(), held.page.local.getItem("rcord.token"), held.sockets()], ["jeton de 8", "jeton de 8", 1]);
    assert.equal(held.users.includes("7"), false);
    assert.equal(held.page.window.reloads, 0);
    assert.equal(held.tab.look.lookOwner(), own("", "8").slice(1));
  });
  await waiting(async (held) => {
    void begin(held.tab, "7");
    await settle();
    held.tab.api.configure({ baseUrl: "https://autre.test" });
    await held.release();
    closed(held, "Session expirée, reconnectez-vous");
  });
});

test("a tab still preparing a look follows the change of account made in another tab, without touching its session", async () => {
  await waiting(async (held) => {
    void begin(held.tab, "7");
    await settle();
    held.page.local.setItem("rcord.activeAccount", "8");
    held.page.local.setItem("rcord.token", "jeton de 8");
    held.page.window.dispatchEvent(Object.assign(storageEvent("rcord.activeAccount"), { newValue: "8" }));
    assert.equal(held.page.window.reloads, 1);
    held.tab.store.dropSession(null);
    assert.equal(held.page.local.getItem("rcord.token"), "jeton de 8");
  });
});

test("a session closed while it was opening does not put its account back on the list", async () => {
  await waiting(async (held) => {
    const accounts = await held.tab.load<Accounts>("accounts");
    void begin(held.tab, "7");
    await settle();
    held.tab.store.dropSession(null);
    await held.release();
    accounts.enroll({ token: "jeton de 7", user: person("7") } as never);
    assert.equal(held.page.local.getItem("rcord.accounts"), null);
  });
});

test("when the look cannot be prepared at all, the session opens and the page says that nothing is lost", async () => {
  await scene(async (page) => {
    page.local.setItem("rcord.customCss.compiled", ":root{--libre:1}");
    const { tab } = await openTab(page);
    blockModule("lookMove", true);
    try {
      void begin(tab, "7");
      await opened(tab, "7");
    } finally {
      blockModule("lookMove", false);
    }
    assert.deepEqual(get(tab.panels.toasts).map((toast) => toast.title), ["Personnalisation non chargée"]);
    assert.equal(page.local.getItem("rcord.customCss.compiled"), ":root{--libre:1}");
  });
});

test("what one account was told is taken off the screen when it leaves", async () => {
  await scene(async (page) => {
    const { tab } = await openTab(page);
    tab.panels.toasts.set([{ id: 1, title: "Rappel", body: "Médecin à 15 h", tone: "event", action: null }]);
    tab.panels.closePanels();
    assert.deepEqual(get(tab.panels.toasts), []);
  });
});

test("the account to erase is noted before anything is loaded to erase it", async () => {
  await scene(async (page) => {
    const { tab } = await openTab(page);
    page.local.setItem("rcord.looks", "1");
    tab.signIn("8");
    const accounts = await tab.load<Accounts>("accounts");
    blockModule("lookMove", true);
    try {
      await accounts.forget({ server: SERVER, id: "7", username: "compte7", display_name: null, avatar_url: null, refresh: null, saved_at: 1 });
    } finally {
      blockModule("lookMove", false);
    }
    assert.deepEqual(JSON.parse(page.local.getItem("rcord.looks.erase") ?? "[]"), [own("", "7").slice(1)]);
    assert.notEqual(page.local.getItem("rcord.looks"), "1", "the next sign-in erases it");
  });
});
