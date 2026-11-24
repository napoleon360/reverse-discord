import { writable, type Readable } from "svelte/store";

export type LocalAction =
  | "palette"
  | "inbox"
  | "search"
  | "help"
  | "toggle-mute"
  | "toggle-deafen"
  | "toggle-priority"
  | "save-replay";
export type GlobalAction = "toggle-mute" | "toggle-deafen";

export type Combo = { ctrl: boolean; alt: boolean; shift: boolean; meta: boolean; key: string };

export type Keybinds = {
  local: Record<LocalAction, string | null>;
  global: Record<GlobalAction, string | null>;
};

export type KeyLike = {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
};

export type BindingIssue = "modifier-only" | "reserved" | "needs-modifier" | "conflict";

export const KEYBINDS_KEY = "rcord.keybinds";
export const SAFE_MODE_COMBO = "Ctrl+Shift+F12";

export const LOCAL_ACTIONS: readonly LocalAction[] = [
  "palette",
  "inbox",
  "search",
  "help",
  "toggle-mute",
  "toggle-deafen",
  "toggle-priority",
  "save-replay",
];
export const GLOBAL_ACTIONS: readonly GlobalAction[] = ["toggle-mute", "toggle-deafen"];

export const LOCAL_LABELS: Readonly<Record<LocalAction, string>> = {
  palette: "Ouvrir la palette de navigation",
  inbox: "Ouvrir la boîte de réception",
  search: "Rechercher dans les messages",
  help: "Afficher l'aide des raccourcis",
  "toggle-mute": "Couper ou rétablir le micro",
  "toggle-deafen": "Activer ou couper la sourdine",
  "toggle-priority": "Activer ou couper la voix prioritaire",
  "save-replay": "Sauvegarder les 30 dernières secondes du Replay vocal",
};

export const GLOBAL_LABELS: Readonly<Record<GlobalAction, string>> = {
  "toggle-mute": "Couper ou rétablir le micro (dans tout Windows)",
  "toggle-deafen": "Activer ou couper la sourdine (dans tout Windows)",
};

export const DEFAULT_KEYBINDS: Keybinds = {
  local: {
    palette: "Ctrl+K",
    inbox: "Ctrl+I",
    search: "Ctrl+F",
    help: "Ctrl+/",
    "toggle-mute": "Ctrl+Shift+M",
    "toggle-deafen": "Ctrl+Shift+D",
    "toggle-priority": "Ctrl+Shift+P",
    "save-replay": "Ctrl+Alt+R",
  },
  global: { "toggle-mute": "Ctrl+Shift+M", "toggle-deafen": null },
};

const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "AltGraph", "OS", "Hyper", "Super"]);
const RESERVED = new Set(["Escape", "Tab", "Enter", " ", "Space", "Backspace"]);
const KEY_ALIASES: Readonly<Record<string, string>> = { Slash: "/", NumpadDivide: "/" };

function normalKey(key: string): string {
  return [...key].length === 1 ? key.toUpperCase() : key;
}

export function parseCombo(text: string | null): Combo | null {
  if (text === null) {
    return null;
  }
  const parts = text.split("+");
  const key = parts.pop();
  if (key === undefined) {
    return null;
  }
  const combo: Combo = { ctrl: false, alt: false, shift: false, meta: false, key: key === "" ? "+" : key };
  for (const part of parts) {
    if (part === "Ctrl") {
      combo.ctrl = true;
    } else if (part === "Alt") {
      combo.alt = true;
    } else if (part === "Shift") {
      combo.shift = true;
    } else if (part === "Meta") {
      combo.meta = true;
    } else if (part !== "") {
      return null;
    }
  }
  return combo.key === "" ? null : combo;
}

export function formatCombo(combo: Combo): string {
  return [combo.ctrl ? "Ctrl" : "", combo.alt ? "Alt" : "", combo.shift ? "Shift" : "", combo.meta ? "Meta" : "", combo.key]
    .filter((part) => part !== "")
    .join("+");
}

function globalKey(event: KeyLike): string {
  const typed = [...event.key].length === 1 ? event.key.toUpperCase() : "";
  return /^[A-Z0-9]$/.test(typed) ? typed : event.code;
}

export function comboFromEvent(event: KeyLike, scope: "local" | "global"): Combo | null {
  if (MODIFIER_KEYS.has(event.key)) {
    return null;
  }
  const key = scope === "global" ? globalKey(event) : normalKey(KEY_ALIASES[event.code] ?? event.key);
  if (key === "" || key === "Unidentified") {
    return null;
  }
  return { ctrl: event.ctrlKey, alt: event.altKey, shift: event.shiftKey, meta: event.metaKey, key };
}

export function matchesCombo(event: KeyLike, binding: string | null): boolean {
  const combo = parseCombo(binding);
  if (combo === null) {
    return false;
  }
  const command = event.ctrlKey || event.metaKey;
  const wantedCommand = combo.ctrl || combo.meta;
  if (command !== wantedCommand || event.altKey !== combo.alt) {
    return false;
  }
  const typed = normalKey(KEY_ALIASES[event.code] ?? event.key);
  const shiftMatters = !(combo.key === "/" || combo.key === "?");
  if (shiftMatters && event.shiftKey !== combo.shift) {
    return false;
  }
  return typed === combo.key || event.code === combo.key;
}

export function comboLabel(binding: string | null, describe: (code: string) => string): string {
  const combo = parseCombo(binding);
  if (combo === null) {
    return "Aucun";
  }
  const key = /^(Key|Digit|Numpad|F\d)/.test(combo.key) || combo.key.length > 1 ? describe(combo.key) : combo.key;
  return [combo.ctrl ? "Ctrl" : "", combo.alt ? "Alt" : "", combo.shift ? "Maj" : "", combo.meta ? "Win" : "", key]
    .filter((part) => part !== "")
    .join(" + ");
}

export function bindingIssue(combo: Combo, scope: "local" | "global"): BindingIssue | null {
  if (MODIFIER_KEYS.has(combo.key)) {
    return "modifier-only";
  }
  const text = formatCombo(combo);
  if (text === SAFE_MODE_COMBO || RESERVED.has(combo.key)) {
    return "reserved";
  }
  const modified = combo.ctrl || combo.alt || combo.meta;
  const functionKey = /^F([1-9]|1\d|2[0-4])$/.test(combo.key);
  if (!modified && !functionKey && (scope === "global" || [...combo.key].length === 1)) {
    return "needs-modifier";
  }
  return null;
}

export function conflicts(binds: Keybinds): Array<[string, string]> {
  const seen = new Map<string, string>();
  const clashes: Array<[string, string]> = [];
  for (const scope of ["local", "global"] as const) {
    const entries = Object.entries(binds[scope]) as Array<[string, string | null]>;
    for (const [action, binding] of entries) {
      if (binding === null) {
        continue;
      }
      const id = `${scope}:${action}`;
      const key = `${scope}:${binding}`;
      const other = seen.get(key);
      if (other === undefined) {
        seen.set(key, id);
      } else {
        clashes.push([other, id]);
      }
    }
  }
  return clashes;
}

function sanitizeBinding(value: unknown, scope: "local" | "global", fallback: string | null): string | null {
  if (value === null) {
    return null;
  }
  if (typeof value !== "string") {
    return fallback;
  }
  const combo = parseCombo(value);
  return combo !== null && bindingIssue(combo, scope) === null ? formatCombo(combo) : fallback;
}

export function normalizeKeybinds(value: unknown): Keybinds {
  const raw = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  const local = (typeof raw.local === "object" && raw.local !== null ? raw.local : {}) as Record<string, unknown>;
  const global = (typeof raw.global === "object" && raw.global !== null ? raw.global : {}) as Record<string, unknown>;
  const next: Keybinds = {
    local: { ...DEFAULT_KEYBINDS.local },
    global: { ...DEFAULT_KEYBINDS.global },
  };
  for (const action of LOCAL_ACTIONS) {
    if (action in local) {
      next.local[action] = sanitizeBinding(local[action], "local", DEFAULT_KEYBINDS.local[action]);
    }
  }
  for (const action of GLOBAL_ACTIONS) {
    if (action in global) {
      next.global[action] = sanitizeBinding(global[action], "global", DEFAULT_KEYBINDS.global[action]);
    }
  }
  return next;
}

export function readKeybinds(stored: string | null): Keybinds {
  if (stored === null) {
    return DEFAULT_KEYBINDS;
  }
  try {
    return normalizeKeybinds(JSON.parse(stored));
  } catch {
    return DEFAULT_KEYBINDS;
  }
}

export function withBinding(
  binds: Keybinds,
  scope: "local" | "global",
  action: LocalAction | GlobalAction,
  binding: string | null,
): Keybinds {
  if (scope === "local") {
    return { ...binds, local: { ...binds.local, [action as LocalAction]: binding } };
  }
  return { ...binds, global: { ...binds.global, [action as GlobalAction]: binding } };
}

function initial(): Keybinds {
  try {
    return readKeybinds(localStorage.getItem(KEYBINDS_KEY));
  } catch {
    return DEFAULT_KEYBINDS;
  }
}

const state = writable<Keybinds>(DEFAULT_KEYBINDS);
let current: Keybinds = DEFAULT_KEYBINDS;

export const keybinds: Readable<Keybinds> = { subscribe: state.subscribe };

export function keybindsNow(): Keybinds {
  return current;
}

export function restoreKeybinds(): void {
  current = initial();
  state.set(current);
}

export function saveKeybinds(next: Keybinds): void {
  current = normalizeKeybinds(next);
  state.set(current);
  try {
    localStorage.setItem(KEYBINDS_KEY, JSON.stringify(current));
  } catch {
    return;
  }
}
