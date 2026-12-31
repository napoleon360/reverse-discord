import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";

const UI = new URL("../src/", import.meta.url);
const SHELL = new URL("../../src-tauri/", import.meta.url);

const INDIRECT = ["nativeCall", "desktopInvoke"];
const CALL = /\b(invoke|nativeCall|desktopInvoke)\s*(?:<[^()]*?>)?\(\s*([^,)\s]+)/g;

type Called = { file: string; window: "main" | "voice-overlay"; via: string; first: string };

function sources(folder: URL): URL[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const here = new URL(`${entry.name}${entry.isDirectory() ? "/" : ""}`, folder);
    return entry.isDirectory() ? sources(here) : /\.(ts|svelte)$/.test(entry.name) ? [here] : [];
  });
}

function capability(name: string): { windows: string[]; commands: string[] } {
  const read = JSON.parse(readFileSync(new URL(`capabilities/${name}.json`, SHELL), "utf8")) as { windows: string[]; permissions: string[] };
  const own = read.permissions.filter((permission) => !permission.startsWith("core:"));
  assert.ok(own.every((permission) => permission.startsWith("allow-")));
  return { windows: read.windows, commands: own.map((permission) => permission.slice(6).replaceAll("-", "_")).sort() };
}

const files = sources(UI);
const calls: Called[] = files.flatMap((file) => {
  const window = file.pathname.includes("/src/overlay/") ? "voice-overlay" : "main";
  return [...readFileSync(file, "utf8").matchAll(CALL)].filter(([, , first]) => !first.endsWith(":")).map(([, via, first]) => ({ file: file.pathname.split("/src/")[1], window, via, first }));
});

const named = (called: Called): string | null => /^"([a-z_]+)"$/.exec(called.first)?.[1] ?? null;

const commandsOf = (window: Called["window"]): string[] =>
  [...new Set(calls.filter((called) => called.window === window).flatMap((called) => named(called) ?? []))].sort();

test("la fenêtre principale appelle exactement les commandes que sa capacité autorise", () => {
  const { windows, commands } = capability("default");
  assert.deepEqual(windows, ["main"]);
  assert.deepEqual(commandsOf("main"), commands);
});

test("l'overlay appelle exactement les commandes que sa capacité autorise, jamais celles du coffre", () => {
  const { windows, commands } = capability("overlay");
  assert.deepEqual(windows, ["voice-overlay"]);
  assert.deepEqual(commandsOf("voice-overlay"), commands);
  assert.equal(commands.some((command) => command.startsWith("vault_")), false);
});

test("la mini-fenêtre de partage n'a droit à aucune commande", () => {
  assert.deepEqual(capability("stream-pip"), { windows: ["stream-pip"], commands: [] });
  assert.equal(readdirSync(new URL("capabilities/", SHELL)).length, 3);
});

test("aucun appel ne passe par un nom que ce contrôle ne sait pas lire", () => {
  const unread = calls.filter((called) => named(called) === null).map(({ file, via, first }) => `${file} ${via} ${first}`);
  assert.deepEqual(unread.sort(), ["components/VoiceDock.svelte invoke command", "lib/passkeys.ts invoke command", "lib/streamPip.ts invoke command"]);
  for (const via of INDIRECT) {
    assert.ok(calls.some((called) => called.via === via && named(called) !== null), via);
  }
  const reach = files.filter((file) => /@tauri-apps\/|__TAURI_INTERNALS__\.|__TAURI__/.test(readFileSync(file, "utf8")));
  const reaching = new Set(calls.map((called) => called.file));
  for (const file of reach) {
    assert.ok(reaching.has(file.pathname.split("/src/")[1]), file.pathname);
  }
});
