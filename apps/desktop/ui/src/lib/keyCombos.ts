import { MODIFIER_KEYS, parseCombo } from "./keybinds";
import type { Combo, KeyLike } from "./keybinds";

const KEY_ALIASES: Readonly<Record<string, string>> = { Slash: "/", NumpadDivide: "/" };

function normalKey(key: string): string {
  return [...key].length === 1 ? key.toUpperCase() : key;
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
