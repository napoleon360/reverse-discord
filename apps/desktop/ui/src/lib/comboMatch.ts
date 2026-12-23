import { parseCombo, typedKey } from "./keybinds";
import type { KeyLike } from "./keybinds";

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
  const typed = typedKey(event);
  const shiftMatters = !(combo.key === "/" || combo.key === "?");
  if (shiftMatters && event.shiftKey !== combo.shift) {
    return false;
  }
  return typed === combo.key || event.code === combo.key;
}
