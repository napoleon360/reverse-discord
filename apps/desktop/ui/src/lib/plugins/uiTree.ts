export const TREE_NODES_MAX = 48;
export const TREE_DEPTH_MAX = 3;
export const TEXT_MAX = 200;
export const LABEL_MAX = 40;
export const BADGE_TEXT_MAX = 24;
export const TITLE_MAX = 40;
export const LIST_ITEMS_MAX = 16;

export const PLUGIN_ICONS = [
  "activity",
  "alert",
  "bell",
  "bookmark",
  "bot",
  "cards",
  "check",
  "clock",
  "compass",
  "eye",
  "flag",
  "gamepad",
  "grid",
  "hash",
  "headphones",
  "home",
  "hourglass",
  "info",
  "mic",
  "moon",
  "music",
  "notebook",
  "pause",
  "pin",
  "play",
  "poll",
  "refresh",
  "rocket",
  "search",
  "signal",
  "sliders",
  "sparkle",
  "star",
  "stop",
  "sun",
  "tag",
  "user",
  "users",
  "volume",
  "waveform",
] as const;

export type PluginIcon = (typeof PLUGIN_ICONS)[number];

export const TONES = ["normal", "muted", "success", "warning", "danger"] as const;

export type Tone = (typeof TONES)[number];

export type UiNode =
  | { type: "text"; text: string; tone: Tone }
  | { type: "heading"; text: string }
  | { type: "badge"; text: string; tone: Tone }
  | { type: "button"; label: string; actionId: string; icon: PluginIcon | null; primary: boolean }
  | { type: "toggle"; label: string; actionId: string; checked: boolean }
  | { type: "progress"; label: string; value: number; max: number }
  | { type: "list"; items: UiNode[] }
  | { type: "divider" };

export type ToolbarSpec = { label: string; icon: PluginIcon; actionId: string; pressed: boolean };

export type PanelSpec = { title: string; tree: UiNode[] };

export type BadgeSpec = { text: string; tone: Tone; icon: PluginIcon | null };

export type Checked<T> = { ok: true; value: T } | { ok: false; error: string };

const ACTION_ID = /^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$/;
const HIDDEN = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F-\u009F\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u206F\uFEFF\uFFF9-\uFFFB]/g;

class Invalid {
  error: string;
  constructor(error: string) {
    this.error = error;
  }
}

function fail(error: string): never {
  throw new Invalid(error);
}

function record(value: unknown, keys: readonly string[], where: string): Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    fail(`${where} : objet attendu`);
  }
  const entry = value as Record<string, unknown>;
  for (const key of Object.keys(entry)) {
    if (!keys.includes(key)) {
      fail(`${where} : clé inconnue « ${key.slice(0, 24)} »`);
    }
  }
  return entry;
}

export function cleanLine(value: unknown, max: number, where: string, allowBreaks = false): string {
  if (typeof value !== "string") {
    fail(`${where} : texte attendu`);
  }
  const flattened = allowBreaks ? value.replace(/\r\n?/g, "\n") : value.replace(/[\r\n\t]+/g, " ");
  const text = flattened.replace(HIDDEN, "").trim();
  if (text === "") {
    fail(`${where} : texte vide`);
  }
  if ([...text].length > max) {
    fail(`${where} : ${max} caractères au plus`);
  }
  return text;
}

function tone(value: unknown, where: string): Tone {
  if (value === undefined) {
    return "normal";
  }
  if (typeof value !== "string" || !(TONES as readonly string[]).includes(value)) {
    fail(`${where} : ton inconnu`);
  }
  return value as Tone;
}

export function iconOf(value: unknown, where: string, optional: true): PluginIcon | null;
export function iconOf(value: unknown, where: string, optional: false): PluginIcon;
export function iconOf(value: unknown, where: string, optional: boolean): PluginIcon | null {
  if (value === undefined && optional) {
    return null;
  }
  if (typeof value !== "string" || !(PLUGIN_ICONS as readonly string[]).includes(value)) {
    fail(`${where} : icône hors de la liste de rcord`);
  }
  return value as PluginIcon;
}

function actionOf(value: unknown, where: string): string {
  if (typeof value !== "string" || !ACTION_ID.test(value)) {
    fail(`${where} : actionId de 1 à 32 caractères (lettres, chiffres, . _ -)`);
  }
  return value;
}

function finite(value: unknown, where: string): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    fail(`${where} : nombre attendu`);
  }
  return value;
}

type Budget = { nodes: number };

function node(value: unknown, depth: number, budget: Budget): UiNode {
  budget.nodes += 1;
  if (budget.nodes > TREE_NODES_MAX) {
    fail(`arbre : ${TREE_NODES_MAX} éléments au plus`);
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    fail("élément : objet attendu");
  }
  const type = (value as Record<string, unknown>).type;
  switch (type) {
    case "text": {
      const entry = record(value, ["type", "text", "tone"], "text");
      return { type, text: cleanLine(entry.text, TEXT_MAX, "text", true), tone: tone(entry.tone, "text") };
    }
    case "heading": {
      const entry = record(value, ["type", "text"], "heading");
      return { type, text: cleanLine(entry.text, TITLE_MAX, "heading") };
    }
    case "badge": {
      const entry = record(value, ["type", "text", "tone"], "badge");
      return { type, text: cleanLine(entry.text, BADGE_TEXT_MAX, "badge"), tone: tone(entry.tone, "badge") };
    }
    case "button": {
      const entry = record(value, ["type", "label", "actionId", "icon", "primary"], "button");
      if (entry.primary !== undefined && typeof entry.primary !== "boolean") {
        fail("button : primary booléen attendu");
      }
      return {
        type,
        label: cleanLine(entry.label, LABEL_MAX, "button"),
        actionId: actionOf(entry.actionId, "button"),
        icon: iconOf(entry.icon, "button", true),
        primary: entry.primary === true,
      };
    }
    case "toggle": {
      const entry = record(value, ["type", "label", "actionId", "checked"], "toggle");
      if (typeof entry.checked !== "boolean") {
        fail("toggle : checked booléen attendu");
      }
      return { type, label: cleanLine(entry.label, LABEL_MAX, "toggle"), actionId: actionOf(entry.actionId, "toggle"), checked: entry.checked };
    }
    case "progress": {
      const entry = record(value, ["type", "label", "value", "max"], "progress");
      const max = entry.max === undefined ? 100 : finite(entry.max, "progress");
      if (max <= 0 || max > 1_000_000) {
        fail("progress : max entre 0 et 1 000 000");
      }
      const current = Math.min(Math.max(finite(entry.value, "progress"), 0), max);
      return { type, label: cleanLine(entry.label, LABEL_MAX, "progress"), value: current, max };
    }
    case "list": {
      const entry = record(value, ["type", "items"], "list");
      if (depth >= TREE_DEPTH_MAX) {
        fail(`list : ${TREE_DEPTH_MAX} niveaux au plus`);
      }
      if (!Array.isArray(entry.items) || entry.items.length > LIST_ITEMS_MAX) {
        fail(`list : ${LIST_ITEMS_MAX} éléments au plus`);
      }
      return { type, items: entry.items.map((item) => node(item, depth + 1, budget)) };
    }
    case "divider": {
      record(value, ["type"], "divider");
      return { type };
    }
    default:
      fail(`type inconnu « ${String(type).slice(0, 24)} » (text, heading, badge, button, toggle, progress, list, divider)`);
  }
}

function attempt<T>(run: () => T): Checked<T> {
  try {
    return { ok: true, value: run() };
  } catch (caught) {
    if (caught instanceof Invalid) {
      return { ok: false, error: caught.error };
    }
    return { ok: false, error: "arbre illisible" };
  }
}

export function checkTree(value: unknown): Checked<UiNode[]> {
  return attempt(() => {
    if (!Array.isArray(value) || value.length === 0 || value.length > LIST_ITEMS_MAX) {
      fail(`arbre : liste de 1 à ${LIST_ITEMS_MAX} éléments attendue`);
    }
    const budget = { nodes: 0 };
    return value.map((item) => node(item, 1, budget));
  });
}

export function checkToolbar(value: unknown): Checked<ToolbarSpec> {
  return attempt(() => {
    const entry = record(value, ["label", "icon", "actionId", "pressed"], "bouton");
    if (entry.pressed !== undefined && typeof entry.pressed !== "boolean") {
      fail("bouton : pressed booléen attendu");
    }
    return {
      label: cleanLine(entry.label, LABEL_MAX, "bouton"),
      icon: iconOf(entry.icon, "bouton", false),
      actionId: actionOf(entry.actionId, "bouton"),
      pressed: entry.pressed === true,
    };
  });
}

export function checkPanel(value: unknown): Checked<PanelSpec> {
  return attempt(() => {
    const entry = record(value, ["title", "tree"], "panneau");
    const tree = checkTree(entry.tree);
    if (!tree.ok) {
      fail(tree.error);
    }
    return { title: cleanLine(entry.title, TITLE_MAX, "panneau"), tree: tree.value };
  });
}

export function checkBadge(value: unknown): Checked<BadgeSpec> {
  return attempt(() => {
    const entry = record(value, ["text", "tone", "icon"], "pastille");
    return { text: cleanLine(entry.text, BADGE_TEXT_MAX, "pastille"), tone: tone(entry.tone, "pastille"), icon: iconOf(entry.icon, "pastille", true) };
  });
}

export function treeText(nodes: readonly UiNode[]): string {
  return nodes
    .map((entry) => {
      switch (entry.type) {
        case "text":
        case "heading":
        case "badge":
          return entry.text;
        case "button":
        case "toggle":
        case "progress":
          return entry.label;
        case "list":
          return treeText(entry.items);
        default:
          return "";
      }
    })
    .filter((text) => text !== "")
    .join(" ");
}
