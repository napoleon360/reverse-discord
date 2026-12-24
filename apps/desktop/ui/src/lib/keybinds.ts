import { writable, type Readable } from "svelte/store";

export type LocalAction =
  | "palette"
  | "inbox"
  | "search"
  | "help"
  | "toggle-mute"
  | "toggle-deafen"
  | "toggle-priority"
  | "save-replay"
  | "save-clip";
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
  "save-clip",
];
export const GLOBAL_ACTIONS: readonly GlobalAction[] = ["toggle-mute", "toggle-deafen"];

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
    "save-clip": "Ctrl+Alt+C",
  },
  global: { "toggle-mute": "Ctrl+Shift+M", "toggle-deafen": null },
};

export const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "AltGraph", "OS", "Hyper", "Super"]);
const KEY_ALIASES: Readonly<Record<string, string>> = { Slash: "/", NumpadDivide: "/" };
const RESERVED = new Set(["Escape", "Tab", "Enter", " ", "Space", "Backspace"]);

export function typedKey(event: KeyLike): string {
  const key = KEY_ALIASES[event.code] ?? event.key;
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
