export type CustomAction =
  | "toggle-mute"
  | "toggle-deafen"
  | "push-to-talk"
  | "toggle-priority"
  | "soundboard"
  | "toggle-camera"
  | "save-clip";

export type CustomKeybind = {
  id: string;
  action: CustomAction;
  combo: string;
  enabled: boolean;
  global: boolean;
  sound?: string | null;
};

export type KeyInput = {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
};

export type MouseInput = { button: number; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean };

export type BindIssue =
  | "invalid"
  | "modifier-only"
  | "needs-modifier"
  | "reserved"
  | "global-mouse"
  | "global-needs-modifier"
  | "sound-missing";

export type FixedBinding = { id: string; label: string; combo: string | null };

export type Conflict = { id: string; with: string[] };

export const CUSTOM_KEYBINDS_MAX = 50;
export const CUSTOM_ACTIONS: readonly CustomAction[] = [
  "toggle-mute",
  "toggle-deafen",
  "push-to-talk",
  "toggle-priority",
  "soundboard",
  "toggle-camera",
  "save-clip",
];
export const CUSTOM_LABELS: Readonly<Record<CustomAction, string>> = {
  "toggle-mute": "Couper / activer le micro",
  "toggle-deafen": "Couper / activer le casque",
  "push-to-talk": "Appuyer-pour-parler",
  "toggle-priority": "Basculer la voix prioritaire",
  soundboard: "Déclencher un son du soundboard",
  "toggle-camera": "Couper / activer la caméra",
  "save-clip": "Enregistrer un clip",
};
export const MOUSE_KEYS: readonly string[] = ["Mouse3", "Mouse4", "Mouse5"];
export const MOUSE_LABELS: Readonly<Record<string, string>> = {
  Mouse3: "Clic molette",
  Mouse4: "Bouton latéral arrière",
  Mouse5: "Bouton latéral avant",
};
export const ISSUE_TEXTS: Readonly<Record<BindIssue, string>> = {
  invalid: "Cette combinaison n'est pas valide.",
  "modifier-only": "Ajoutez une touche à Ctrl, Alt ou Maj.",
  "needs-modifier": "Ajoutez Ctrl, Alt ou Win, ou choisissez une touche F1 à F24, du pavé numérique ou un bouton de souris.",
  reserved: "Cette combinaison est réservée (Échap, Tab, Entrée, Espace, Retour arrière ou Ctrl+Maj+F12).",
  "global-mouse": "Les boutons de souris ne marchent que dans la fenêtre de rcord.",
  "global-needs-modifier":
    "Un raccourci global exige Ctrl, Alt ou Win, sauf sur les touches F1 à F24 et le pavé numérique : une touche seule capterait votre saisie dans les autres applications.",
  "sound-missing": "Choisissez le son à déclencher.",
};

const MODIFIERS = ["Ctrl", "Alt", "Shift", "Meta"] as const;
const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "AltGraph", "OS", "Hyper", "Super"]);
const RESERVED = new Set(["Escape", "Tab", "Enter", "Space", "Backspace", " "]);
const SAFE_MODE = "Ctrl+Shift+F12";
const BARE_KEY = /^(F([1-9]|1\d|2[0-4])|Numpad.+|Pause|ScrollLock|Insert|ContextMenu|Mouse[345])$/;
const GLOBAL_BARE_KEY = /^(F([1-9]|1\d|2[0-4])|Numpad.+)$/;
const NAMED_KEY = /^[A-Za-z][A-Za-z0-9]{1,23}$/;
const BIND_ID = /^[A-Za-z0-9_-]{1,32}$/;
const SOUND = /^([a-z]+(-[a-z]+)*|\d{1,20})$/;
const COMBO_MAX = 48;

function validKey(key: string): boolean {
  const characters = [...key];
  if (characters.length === 1) {
    return !/\s/.test(key) && !/\p{Cc}/u.test(key);
  }
  return NAMED_KEY.test(key);
}

export function canonicalCombo(raw: string | null | undefined): string | null {
  if (typeof raw !== "string" || raw === "" || [...raw].length > COMBO_MAX) {
    return null;
  }
  const parts = raw.split("+");
  let key = parts.pop() ?? "";
  if (key === "") {
    if (parts[parts.length - 1] !== "") {
      return null;
    }
    parts.pop();
    key = "+";
  }
  const held = [false, false, false, false];
  for (const part of parts) {
    const index = MODIFIERS.indexOf(part as (typeof MODIFIERS)[number]);
    if (index < 0 || held[index]) {
      return null;
    }
    held[index] = true;
  }
  if ((MODIFIERS as readonly string[]).includes(key) || !validKey(key)) {
    return null;
  }
  const shown = [...key].length === 1 ? key.toUpperCase() : key;
  return [...MODIFIERS.filter((_, index) => held[index]), shown].join("+");
}

export function comboKey(combo: string): string {
  if (combo === "+" || combo.endsWith("++")) {
    return "+";
  }
  return combo.slice(combo.lastIndexOf("+") + 1);
}

export function comboModifiers(combo: string): Set<string> {
  const key = comboKey(combo);
  const head = combo.slice(0, combo.length - key.length);
  return new Set(head.split("+").filter((part) => part !== ""));
}

export function globalComboAllowed(combo: string): boolean {
  const canonical = canonicalCombo(combo);
  if (canonical === null) {
    return false;
  }
  const modifiers = comboModifiers(canonical);
  const commanded = modifiers.has("Ctrl") || modifiers.has("Alt") || modifiers.has("Meta");
  return commanded || GLOBAL_BARE_KEY.test(comboKey(canonical));
}

export function isMouseCombo(combo: string): boolean {
  return MOUSE_KEYS.includes(comboKey(combo));
}

function withModifiers(input: Omit<KeyInput, "key" | "code">, key: string): string {
  return [input.ctrlKey ? "Ctrl" : "", input.altKey ? "Alt" : "", input.shiftKey ? "Shift" : "", input.metaKey ? "Meta" : "", key]
    .filter((part) => part !== "")
    .join("+");
}

export function keyName(input: Pick<KeyInput, "key" | "code">): string | null {
  if (MODIFIER_KEYS.has(input.key)) {
    return null;
  }
  const typed = [...input.key].length === 1 ? input.key.toUpperCase() : "";
  if (/^[A-Z0-9]$/.test(typed)) {
    return typed;
  }
  if (input.code === "" || input.code === "Unidentified") {
    return null;
  }
  return NAMED_KEY.test(input.code) ? input.code : null;
}

export function comboFromKey(input: KeyInput): string | null {
  const key = keyName(input);
  return key === null ? null : canonicalCombo(withModifiers(input, key));
}

export function mouseKey(button: number): string | null {
  if (button === 1) {
    return "Mouse3";
  }
  if (button === 3) {
    return "Mouse4";
  }
  return button === 4 ? "Mouse5" : null;
}

export function comboFromMouse(input: MouseInput): string | null {
  const key = mouseKey(input.button);
  return key === null ? null : canonicalCombo(withModifiers(input, key));
}

export function sameCombo(left: string | null, right: string | null): boolean {
  const a = canonicalCombo(left);
  return a !== null && a === canonicalCombo(right);
}

export function bindIssue(bind: CustomKeybind): BindIssue | null {
  const combo = canonicalCombo(bind.combo);
  if (combo === null) {
    return bind.combo.split("+").every((part) => MODIFIERS.includes(part as (typeof MODIFIERS)[number]))
      ? "modifier-only"
      : "invalid";
  }
  const key = comboKey(combo);
  const modifiers = comboModifiers(combo);
  const commanded = modifiers.has("Ctrl") || modifiers.has("Alt") || modifiers.has("Meta");
  if (combo === SAFE_MODE || (RESERVED.has(key) && !commanded)) {
    return "reserved";
  }
  if (!commanded && !BARE_KEY.test(key)) {
    return "needs-modifier";
  }
  if (bind.global && isMouseCombo(combo)) {
    return "global-mouse";
  }
  if (bind.global && !globalComboAllowed(combo)) {
    return "global-needs-modifier";
  }
  if (bind.action === "soundboard" && (typeof bind.sound !== "string" || !SOUND.test(bind.sound))) {
    return "sound-missing";
  }
  return null;
}

export function findConflicts(binds: readonly CustomKeybind[], fixed: readonly FixedBinding[] = []): Conflict[] {
  const conflicts: Conflict[] = [];
  for (const bind of binds) {
    if (!bind.enabled) {
      continue;
    }
    const others = [
      ...binds.filter((other) => other.id !== bind.id && other.enabled && sameCombo(other.combo, bind.combo)).map((other) => other.id),
      ...fixed.filter((entry) => sameCombo(entry.combo, bind.combo)).map((entry) => entry.id),
    ];
    if (others.length > 0) {
      conflicts.push({ id: bind.id, with: others });
    }
  }
  return conflicts;
}

function readBind(value: unknown): CustomKeybind | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  const action = CUSTOM_ACTIONS.find((entry) => entry === raw.action);
  const combo = canonicalCombo(typeof raw.combo === "string" ? raw.combo : null);
  if (typeof raw.id !== "string" || !BIND_ID.test(raw.id) || action === undefined || combo === null) {
    return null;
  }
  const bind: CustomKeybind = {
    id: raw.id,
    action,
    combo,
    enabled: raw.enabled !== false,
    global: raw.global === true && !isMouseCombo(combo) && globalComboAllowed(combo),
  };
  if (action === "soundboard") {
    bind.sound = typeof raw.sound === "string" && SOUND.test(raw.sound) ? raw.sound : null;
  }
  return bind;
}

export function normalizeCustomKeybinds(value: unknown): CustomKeybind[] {
  const listed = Array.isArray(value)
    ? value
    : typeof value === "object" && value !== null && Array.isArray((value as { keybinds?: unknown }).keybinds)
      ? (value as { keybinds: unknown[] }).keybinds
      : [];
  const seen = new Set<string>();
  const kept: CustomKeybind[] = [];
  for (const entry of listed) {
    const bind = readBind(entry);
    if (bind !== null && !seen.has(bind.id) && kept.length < CUSTOM_KEYBINDS_MAX) {
      seen.add(bind.id);
      kept.push(bind);
    }
  }
  return kept;
}

export function nextBindId(binds: readonly CustomKeybind[]): string {
  const taken = new Set(binds.map((bind) => bind.id));
  let index = binds.length + 1;
  while (taken.has(`kb-${index}`)) {
    index += 1;
  }
  return `kb-${index}`;
}

export function matchesKey(input: KeyInput, combo: string): boolean {
  const wanted = canonicalCombo(combo);
  return wanted !== null && !isMouseCombo(wanted) && comboFromKey(input) === wanted;
}

export function matchesMouse(input: MouseInput, combo: string): boolean {
  const wanted = canonicalCombo(combo);
  return wanted !== null && isMouseCombo(wanted) && comboFromMouse(input) === wanted;
}

export function firesOnRelease(action: CustomAction): boolean {
  return action === "push-to-talk";
}

export function holdsInFields(combo: string): boolean {
  const modifiers = comboModifiers(combo);
  return modifiers.has("Ctrl") || modifiers.has("Alt") || modifiers.has("Meta") || /^F\d+$/.test(comboKey(combo)) || isMouseCombo(combo);
}

export function describeCombo(combo: string | null, describe: (code: string) => string = (code) => code): string {
  const canonical = canonicalCombo(combo);
  if (canonical === null) {
    return "Aucun";
  }
  const key = comboKey(canonical);
  const modifiers = comboModifiers(canonical);
  const shown = MOUSE_LABELS[key] ?? ([...key].length === 1 ? key : describe(key));
  return [modifiers.has("Ctrl") ? "Ctrl" : "", modifiers.has("Alt") ? "Alt" : "", modifiers.has("Shift") ? "Maj" : "", modifiers.has("Meta") ? "Win" : "", shown]
    .filter((part) => part !== "")
    .join(" + ");
}
