import { MODIFIER_KEYS, parseCombo, typedKey } from "./keybinds";
import type { Combo, KeyLike } from "./keybinds";
import { shownKeys } from "./modKeys";

function globalKey(event: KeyLike): string {
  const typed = [...event.key].length === 1 ? event.key.toUpperCase() : "";
  return /^[A-Z0-9]$/.test(typed) ? typed : event.code;
}

export function comboFromEvent(event: KeyLike, scope: "local" | "global"): Combo | null {
  if (MODIFIER_KEYS.has(event.key)) {
    return null;
  }
  const key = scope === "global" ? globalKey(event) : typedKey(event);
  if (key === "" || key === "Unidentified") {
    return null;
  }
  return { ctrl: event.ctrlKey, alt: event.altKey, shift: event.shiftKey, meta: event.metaKey, key };
}

export function comboLabel(binding: string | null, describe: (code: string) => string): string {
  const combo = parseCombo(binding);
  if (combo === null) {
    return "Aucun";
  }
  const key = /^(Key|Digit|Numpad|F\d)/.test(combo.key) || combo.key.length > 1 ? describe(combo.key) : combo.key;
  const held = [combo.ctrl ? "Ctrl" : "", combo.alt ? "Alt" : "", combo.shift ? "Maj" : "", combo.meta ? "Win" : ""];
  return shownKeys([...held, key].filter((part) => part !== "").join(" + "));
}
