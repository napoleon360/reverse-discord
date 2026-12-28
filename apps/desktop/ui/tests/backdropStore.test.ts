import assert from "node:assert/strict";
import { test } from "node:test";
import { FakeStorage } from "./support/dom.ts";
import { hookModules } from "./support/modules.ts";

hookModules();
const { wearLook } = await import("../src/lib/look.ts");
const { clearPersonalBackdrop, loadPersonalBackdrop, savePersonalBackdrop } = await import("../src/lib/backdropStore.ts");

const PICTURE = "data:image/jpeg;base64,QUJD";
const OTHER = "data:image/jpeg;base64,REVG";

type Handler = (() => void) | null;

function camera(): { rows: Map<string, unknown>; full: boolean } {
  const device = { rows: new Map<string, unknown>(), full: false };
  const transactionOf = (_: string, mode: string) => {
    const staged = new Map(device.rows);
    const transaction = { error: null as DOMException | null, oncomplete: null as Handler, onabort: null as Handler, objectStore: () => store };
    const ask = (run: () => unknown) => {
      const pending = { result: undefined as unknown, error: null, onsuccess: null as Handler, onerror: null as Handler };
      setImmediate(() => {
        pending.result = run();
        pending.onsuccess?.();
        setImmediate(() => {
          if (mode === "readwrite" && device.full) {
            transaction.error = new DOMException("full", "QuotaExceededError");
            transaction.onabort?.();
            return;
          }
          if (mode === "readwrite") {
            device.rows = staged;
          }
          transaction.oncomplete?.();
        });
      });
      return pending;
    };
    const store = {
      get: (key: string) => ask(() => staged.get(key)),
      put: (value: unknown, key: string) => ask(() => staged.set(key, value) && key),
      delete: (key: string) => ask(() => void staged.delete(key)),
    };
    return transaction;
  };
  const open = () => {
    const opened = { result: { transaction: transactionOf, close: () => undefined }, onsuccess: null as Handler };
    setImmediate(() => opened.onsuccess?.());
    return opened;
  };
  Object.defineProperty(globalThis, "indexedDB", { configurable: true, value: { open } });
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: new FakeStorage() });
  localStorage.setItem("rcord.looks", "1");
  wearLook("https://rcord.test|7");
  return device;
}

test("a camera picture is announced as saved or erased only once the browser has kept the change", async () => {
  const device = camera();
  assert.equal(await savePersonalBackdrop(PICTURE), true);
  assert.equal(await loadPersonalBackdrop(), PICTURE);
  device.full = true;
  assert.equal(await savePersonalBackdrop(OTHER), false, "refused at the last moment, after the request had succeeded");
  assert.equal(await clearPersonalBackdrop(), false);
  assert.equal(await loadPersonalBackdrop(), PICTURE);
  device.full = false;
  assert.equal(await clearPersonalBackdrop(), true);
  assert.equal(await loadPersonalBackdrop(), null);
});
