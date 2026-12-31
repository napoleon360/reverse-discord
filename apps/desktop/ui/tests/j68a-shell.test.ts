import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { enter, openVoiceRig, requests, turns } from "./support/voiceRig.ts";

const { store } = await openVoiceRig();
const { comboLabel } = await import("../src/lib/keyCombos.ts");
const { describeCombo } = await import("../src/lib/customKeybinds.ts");
const { shownKeys } = await import("../src/lib/modKeys.ts");
const { SYSTEM_LABELS, systemOf } = await import("../src/lib/platform.ts");
const { forgetCaps } = await import("../src/lib/engineCaps.ts");
const { noCallsText, tellNoCalls } = await import("../src/lib/noCalls.ts");
const { toasts } = await import("../src/lib/panels.ts");
const { SETTINGS_TREE } = await import("../src/lib/settingsTree.ts").then((tree) => ({ SETTINGS_TREE: Object.values(tree).flat() as { id?: string; label?: { fr: string; en: string } }[] }));

const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0";

test("les raccourcis disent Ctrl partout, et Cmd sur un Mac", () => {
  for (const text of ["Ctrl+Maj+X", "Ctrl + K", "Ctrl F", "Alt + F10", "Win + K", "Maj + F3"]) {
    assert.equal(shownKeys(text, false), text);
  }
  assert.equal(shownKeys("Ctrl+Maj+X", true), "Cmd+Maj+X");
  assert.equal(shownKeys("Ctrl F", true), "Cmd F");
  assert.equal(shownKeys("Alt + F10", true), "Option + F10");
  assert.equal(shownKeys("Win + K", true), "Cmd + K");
  assert.equal(shownKeys("Ctrl + Win + K", true), "Ctrl + Cmd + K");
  assert.equal(shownKeys("Contrôle, Alternance", true), "Contrôle, Alternance");
});

test("l'affichage d'un raccourci enregistré garde ses mots sous Windows", () => {
  assert.equal(comboLabel("Ctrl+Shift+M", (code) => code), "Ctrl + Maj + M");
  assert.equal(shownKeys(describeCombo("Ctrl+Alt+R")), "Ctrl + Alt + R");
  assert.equal(shownKeys(describeCombo("Ctrl+Alt+R"), true), "Cmd + Option + R");
  assert.equal(comboLabel(null, (code) => code), "Aucun");
});

test("le système vient du moteur, et un moteur inconnu garde les réglages de Windows", () => {
  assert.equal(systemOf(WINDOWS), "windows");
  assert.equal(systemOf("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15"), "macos");
  assert.equal(systemOf("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15"), "linux");
  assert.equal(systemOf(""), "windows");
  assert.equal(`rcord pour ${SYSTEM_LABELS.windows}`, "rcord pour Windows (WebView2)");
});

test("l'onglet des réglages s'appelle « Bureau »", () => {
  assert.deepEqual(SETTINGS_TREE.find((entry) => entry?.id === "desktop")?.label, { fr: "Bureau", en: "Desktop" });
});

test("sans RTCPeerConnection, rien n'est demandé au serveur et la personne sait quoi faire", async () => {
  await enter(store, "20");
  assert.ok(requests.some(({ path }) => path.endsWith("/voice/join")));
  store.app.update((state) => ({ ...state, voice: { ...state.voice, connected: false } }));
  Object.defineProperty(globalThis, "RTCPeerConnection", { configurable: true, writable: true, value: undefined });
  forgetCaps();
  requests.length = 0;
  toasts.set([]);
  await enter(store, "21");
  await turns();
  assert.deepEqual(requests.filter(({ path }) => path.endsWith("/voice/join")), []);
  const [toast] = get(toasts);
  assert.equal(toast.title, "Appel impossible ici");
  assert.equal(toast.body, noCallsText(false));
  assert.equal(toast.action, null);
});

test("dans l'application de bureau, l'avis ouvre l'instance dans le navigateur", () => {
  toasts.set([]);
  const opened: unknown[][] = [];
  Object.defineProperty(globalThis, "window", { configurable: true, writable: true, value: { open: (...input: unknown[]) => opened.push(input) } });
  tellNoCalls("https://rcord.example", true);
  const [toast] = get(toasts);
  assert.equal(toast.body, noCallsText(true));
  assert.equal(toast.action?.label, "Ouvrir dans un navigateur");
  toast.action?.run();
  assert.deepEqual(opened, [["https://rcord.example", "_blank", "noopener,noreferrer"]]);
});
