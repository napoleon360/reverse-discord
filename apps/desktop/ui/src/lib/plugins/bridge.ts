import type { BadgeSpec, PanelSpec, ToolbarSpec, UiNode } from "./uiTree";
import { checkBadge, checkPanel, checkToolbar, checkTree, cleanLine } from "./uiTree";

export const TOKEN_BYTES = 32;
export const MESSAGE_MAX_BYTES = 64 * 1024;
export const CALLS_PER_SECOND_MAX = 30;
export const CALL_WINDOW_MS = 1_000;
export const TOASTS_MAX = 3;
export const TOAST_WINDOW_MS = 10_000;
export const TOAST_TEXT_MAX = 200;
export const HEARTBEAT_MS = 500;
export const BLOCK_LIMIT_MS = 2_000;
export const LOAD_LIMIT_MS = 10_000;
export const CRASH_LIMIT = 2;
export const STABLE_AFTER_MS = 60_000;
export const COMMANDS_MAX = 8;
export const COMMAND_DESCRIPTION_MAX = 100;
export const REPLY_TEXT_MAX = 2_000;
export const STORAGE_MAX_BYTES = 64 * 1024;
export const STORAGE_KEY_PATTERN = /^[A-Za-z0-9._:-]{1,64}$/;
export const CSS_MAX_BYTES = 256 * 1024;
export const KV_PREFIX = "mod_kv:";

export const SANDBOX_ROUTE = "/plugin-sandbox";
export const SANDBOX_ATTRIBUTE = "allow-scripts";
export const FRAME_PERMISSIONS =
  "accelerometer 'none'; autoplay 'none'; camera 'none'; clipboard-read 'none'; clipboard-write 'none'; display-capture 'none'; encrypted-media 'none'; fullscreen 'none'; geolocation 'none'; gyroscope 'none'; hid 'none'; idle-detection 'none'; magnetometer 'none'; microphone 'none'; midi 'none'; payment 'none'; publickey-credentials-get 'none'; screen-wake-lock 'none'; serial 'none'; usb 'none'; xr-spatial-tracking 'none'";

export const COMMAND_PATTERN = /^(?=.{5,32}$)(?:mod(?:-[a-z0-9]+)+|[a-z0-9]+(?:-[a-z0-9]+)*-mod)$/;

export type FrameKind = "m" | "s" | "t" | "c";

export type Frame = { kind: FrameKind; payload: string };

export type Call =
  | { method: "ui.setToolbarButton"; params: ToolbarSpec }
  | { method: "ui.clearToolbarButton"; params: null }
  | { method: "ui.setPanel"; params: PanelSpec }
  | { method: "ui.clearPanel"; params: null }
  | { method: "ui.setBadge"; params: BadgeSpec }
  | { method: "ui.clearBadge"; params: null }
  | { method: "commands.register"; params: { name: string; description: string } }
  | { method: "commands.unregister"; params: { name: string } }
  | { method: "commands.reply"; params: { invocation: string; text: string | null; tree: UiNode[] | null } }
  | { method: "storage.get"; params: { key: string } }
  | { method: "storage.set"; params: { key: string; value: string } }
  | { method: "storage.remove"; params: { key: string } }
  | { method: "storage.keys"; params: null }
  | { method: "notify.toast"; params: { text: string } }
  | { method: "sounds.override"; params: { sound: string; file: string } }
  | { method: "sounds.reset"; params: { sound: string } }
  | { method: "theme.setCss"; params: { css: string } }
  | { method: "theme.clearCss"; params: null };

export type Method = Call["method"];

export type Inbound =
  | { kind: "ready" }
  | { kind: "pong"; n: number }
  | ({ kind: "call"; id: number } & Call)
  | { kind: "refused"; id: number | null; code: RefusalCode; message: string };

export type RefusalCode = "schema" | "permission" | "unknown-method";

export type Violation = "size" | "rate" | "type" | "crash" | "blocked";

export const VIOLATION_TEXT: Readonly<Record<Violation, string>> = {
  size: "il a envoyé un message de plus de 64 Ko",
  rate: "il a dépassé 30 appels par seconde",
  type: "il a envoyé un message qui n'est pas du texte",
  crash: "il a planté deux fois de suite",
  blocked: "il est resté bloqué plus de 2 secondes",
};

export const METHOD_PERMISSIONS: Readonly<Record<Method, string>> = {
  "ui.setToolbarButton": "ui:toolbar-button",
  "ui.clearToolbarButton": "ui:toolbar-button",
  "ui.setPanel": "ui:sidebar-panel",
  "ui.clearPanel": "ui:sidebar-panel",
  "ui.setBadge": "ui:status-badge",
  "ui.clearBadge": "ui:status-badge",
  "commands.register": "commands:register",
  "commands.unregister": "commands:register",
  "commands.reply": "commands:register",
  "storage.get": "storage:local",
  "storage.set": "storage:local",
  "storage.remove": "storage:local",
  "storage.keys": "storage:local",
  "notify.toast": "notifications:toast",
  "sounds.override": "sounds:override",
  "sounds.reset": "sounds:override",
  "theme.setCss": "theme:css",
  "theme.clearCss": "theme:css",
};

export const EVENT_PERMISSIONS: Readonly<Record<string, string>> = {
  voice: "events:voice",
  presence: "events:presence",
  activity: "events:activity",
  ui: "events:ui",
};

const encoder = new TextEncoder();

export function exactBytes(text: string): number {
  return encoder.encode(text).length;
}

export function newToken(random: (bytes: Uint8Array) => Uint8Array): string {
  return Array.from(random(new Uint8Array(TOKEN_BYTES)), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function tokensMatch(expected: string, received: string): boolean {
  if (expected.length !== received.length) {
    return false;
  }
  let difference = 0;
  for (let index = 0; index < expected.length; index += 1) {
    difference |= expected.charCodeAt(index) ^ received.charCodeAt(index);
  }
  return difference === 0;
}

export type FrameCheck = { ok: true; frame: Frame } | { ok: false; violation: Violation | null };

export function readFrame(data: unknown, token: string, origin: string, fromFrame: boolean): FrameCheck {
  if (!fromFrame || origin !== "null") {
    return { ok: false, violation: null };
  }
  if (typeof data !== "string") {
    return { ok: false, violation: null };
  }
  if (data.length < token.length + 1 || !tokensMatch(token, data.slice(0, token.length))) {
    return { ok: false, violation: null };
  }
  const kind = data.charAt(token.length);
  const payload = data.slice(token.length + 1);
  if (kind === "s") {
    return { ok: false, violation: "size" };
  }
  if (kind === "t") {
    return { ok: false, violation: "type" };
  }
  if (kind === "c") {
    return { ok: true, frame: { kind, payload: payload.slice(0, 200) } };
  }
  if (kind !== "m") {
    return { ok: false, violation: null };
  }
  if (payload.length > MESSAGE_MAX_BYTES || exactBytes(payload) > MESSAGE_MAX_BYTES) {
    return { ok: false, violation: "size" };
  }
  return { ok: true, frame: { kind, payload } };
}

function plainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function onlyKeys(value: Record<string, unknown>, keys: readonly string[]): boolean {
  return Object.keys(value).every((key) => keys.includes(key));
}

class Bad {
  message: string;
  constructor(message: string) {
    this.message = message;
  }
}

function bad(message: string): never {
  throw new Bad(message);
}

function params(value: unknown, keys: readonly string[]): Record<string, unknown> {
  if (!plainObject(value) || !onlyKeys(value, keys)) {
    bad(`paramètres attendus : ${keys.join(", ") || "aucun"}`);
  }
  return value;
}

function none(value: unknown): null {
  if (value !== null && !(plainObject(value) && Object.keys(value).length === 0)) {
    bad("aucun paramètre attendu");
  }
  return null;
}

function key(value: unknown): string {
  if (typeof value !== "string" || !STORAGE_KEY_PATTERN.test(value)) {
    bad("clé de 1 à 64 caractères (lettres, chiffres, . _ : -)");
  }
  return value;
}

function checked<T>(result: { ok: true; value: T } | { ok: false; error: string }): T {
  if (!result.ok) {
    bad(result.error);
  }
  return result.value;
}

function word(value: unknown, pattern: RegExp, what: string): string {
  if (typeof value !== "string" || !pattern.test(value)) {
    bad(what);
  }
  return value;
}

const SOUND_ID = /^[a-z]+(?:\.[a-z-]+)+$/;
const FILE_PATH = /^[A-Za-z0-9._/-]{1,128}$/;
const INVOCATION = /^[0-9a-f]{16}$/;

function callOf(method: Method, raw: unknown): Call {
  switch (method) {
    case "ui.setToolbarButton":
      return { method, params: checked(checkToolbar(raw)) };
    case "ui.setPanel":
      return { method, params: checked(checkPanel(raw)) };
    case "ui.setBadge":
      return { method, params: checked(checkBadge(raw)) };
    case "ui.clearToolbarButton":
    case "ui.clearPanel":
    case "ui.clearBadge":
    case "storage.keys":
    case "theme.clearCss":
      return { method, params: none(raw) };
    case "commands.register": {
      const entry = params(raw, ["name", "description"]);
      return {
        method,
        params: {
          name: word(entry.name, COMMAND_PATTERN, "nom de commande « mod-… » ou « …-mod » en minuscules, 5 à 32 caractères"),
          description: cleanLine(entry.description, COMMAND_DESCRIPTION_MAX, "description"),
        },
      };
    }
    case "commands.unregister": {
      const entry = params(raw, ["name"]);
      return { method, params: { name: word(entry.name, COMMAND_PATTERN, "nom de commande inconnu") } };
    }
    case "commands.reply": {
      const entry = params(raw, ["invocation", "text", "tree"]);
      const text = entry.text === undefined || entry.text === null ? null : cleanLine(entry.text, REPLY_TEXT_MAX, "réponse", true);
      const tree = entry.tree === undefined || entry.tree === null ? null : checked(checkTree(entry.tree));
      if (text === null && tree === null) {
        bad("réponse vide : text ou tree attendu");
      }
      return { method, params: { invocation: word(entry.invocation, INVOCATION, "invocation inconnue"), text, tree } };
    }
    case "storage.get":
    case "storage.remove":
      return { method, params: { key: key(params(raw, ["key"]).key) } };
    case "storage.set": {
      const entry = params(raw, ["key", "value"]);
      if (typeof entry.value !== "string") {
        bad("valeur texte attendue (utilisez JSON.stringify)");
      }
      return { method, params: { key: key(entry.key), value: entry.value } };
    }
    case "notify.toast":
      return { method, params: { text: cleanLine(params(raw, ["text"]).text, TOAST_TEXT_MAX, "notification") } };
    case "sounds.override": {
      const entry = params(raw, ["sound", "file"]);
      return {
        method,
        params: {
          sound: word(entry.sound, SOUND_ID, "identifiant de son inconnu"),
          file: word(entry.file, FILE_PATH, "chemin d'un son embarqué attendu, jamais une adresse"),
        },
      };
    }
    case "sounds.reset":
      return { method, params: { sound: word(params(raw, ["sound"]).sound, SOUND_ID, "identifiant de son inconnu") } };
    case "theme.setCss": {
      const entry = params(raw, ["css"]);
      if (typeof entry.css !== "string" || exactBytes(entry.css) > CSS_MAX_BYTES) {
        bad("feuille CSS de 256 Ko au plus attendue");
      }
      return { method, params: { css: entry.css } };
    }
  }
}

export function readInbound(payload: string, granted: readonly string[]): Inbound {
  let raw: unknown;
  try {
    raw = JSON.parse(payload);
  } catch {
    return { kind: "refused", id: null, code: "schema", message: "message illisible" };
  }
  if (!plainObject(raw)) {
    return { kind: "refused", id: null, code: "schema", message: "objet attendu" };
  }
  if (onlyKeys(raw, ["ready"]) && raw.ready === 1) {
    return { kind: "ready" };
  }
  if (onlyKeys(raw, ["pong"]) && typeof raw.pong === "number" && Number.isSafeInteger(raw.pong)) {
    return { kind: "pong", n: raw.pong };
  }
  const id = raw.id;
  if (typeof id !== "number" || !Number.isSafeInteger(id) || id <= 0 || !onlyKeys(raw, ["id", "method", "params"])) {
    return { kind: "refused", id: null, code: "schema", message: "appel attendu : { id, method, params }" };
  }
  const method = raw.method;
  if (typeof method !== "string" || !Object.hasOwn(METHOD_PERMISSIONS, method)) {
    return { kind: "refused", id, code: "unknown-method", message: `méthode inconnue « ${String(method).slice(0, 32)} »` };
  }
  const permission = METHOD_PERMISSIONS[method as Method];
  if (!granted.includes(permission)) {
    return { kind: "refused", id, code: "permission", message: `permission « ${permission} » non accordée` };
  }
  try {
    return { kind: "call", id, ...callOf(method as Method, raw.params) };
  } catch (caught) {
    return { kind: "refused", id, code: "schema", message: caught instanceof Bad ? caught.message : "paramètres illisibles" };
  }
}

export class Meter {
  private readonly hits: number[] = [];
  private readonly limit: number;
  private readonly windowMs: number;

  constructor(limit: number, windowMs: number) {
    this.limit = limit;
    this.windowMs = windowMs;
  }

  allow(now: number): boolean {
    while (this.hits.length > 0 && now - this.hits[0] >= this.windowMs) {
      this.hits.shift();
    }
    if (this.hits.length >= this.limit) {
      return false;
    }
    this.hits.push(now);
    return true;
  }
}

export type Beat = { sent: number; n: number };

export class Heartbeat {
  private next = 1;
  private answered = 0;
  private oldest: Beat | null = null;
  private answeredAt: number;
  private lastTick: number;

  constructor(now: number) {
    this.answeredAt = now;
    this.lastTick = now;
  }

  ping(now: number): number {
    const n = this.next;
    this.next += 1;
    if (this.oldest === null) {
      this.oldest = { sent: now, n };
    }
    return n;
  }

  pong(n: number, now: number): boolean {
    if (n <= this.answered || n >= this.next) {
      return false;
    }
    this.answered = n;
    if (this.oldest !== null && n >= this.oldest.n) {
      this.oldest = null;
      this.answeredAt = now;
    }
    return true;
  }

  resume(now: number): void {
    this.oldest = null;
    this.answeredAt = now;
    this.lastTick = now;
  }

  blocked(now: number, visible: boolean): boolean {
    const hostLag = now - this.lastTick;
    this.lastTick = now;
    if (!visible || hostLag > BLOCK_LIMIT_MS / 2) {
      this.resume(now);
      return false;
    }
    return this.oldest !== null && now - this.oldest.sent > BLOCK_LIMIT_MS;
  }

  lastAnswer(): number {
    return this.answeredAt;
  }
}

export type Admission = "pong" | "ready" | "metered";

export function admit(inbound: Inbound, beat: Heartbeat, ready: boolean, now: number): Admission {
  if (inbound.kind === "pong" && beat.pong(inbound.n, now)) {
    return "pong";
  }
  if (inbound.kind === "ready" && !ready) {
    return "ready";
  }
  return "metered";
}

export type CrashBook = { count: number; at: number };

export function crashVerdict(book: CrashBook, now: number): { book: CrashBook; quarantine: boolean } {
  const count = now - book.at > STABLE_AFTER_MS ? 1 : book.count + 1;
  return { book: { count, at: now }, quarantine: count >= CRASH_LIMIT };
}

export function commandOf(content: string): { name: string; args: string } | null {
  const matched = /^\/([A-Za-z0-9-]{1,40})(?:\s+([\s\S]*))?$/.exec(content.trim());
  if (matched === null) {
    return null;
  }
  const name = matched[1].toLowerCase();
  return COMMAND_PATTERN.test(name) ? { name, args: (matched[2] ?? "").trim() } : null;
}

export function kvBytes(entries: Readonly<Record<string, string>>): number {
  return exactBytes(JSON.stringify(entries));
}

export function sandboxUrl(location: Pick<Location, "protocol" | "hostname" | "origin">): string {
  if (location.protocol === "tauri:") {
    return "rcord-sandbox://localhost/";
  }
  if (location.hostname === "tauri.localhost") {
    return `${location.protocol}//rcord-sandbox.localhost/`;
  }
  return `${location.origin}${SANDBOX_ROUTE}`;
}
