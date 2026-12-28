import { get } from "svelte/store";
import { mount, unmount } from "svelte";
import PluginSlot from "../../components/plugins/PluginSlot.svelte";
import { appearance } from "../appearance";
import { setPluginSoundOverrides } from "../audio/soundEngine";
import type { EngineBuffer, SoundOverride } from "../audio/soundEngine";
import { SOUND_MANIFEST } from "../audio/soundManifest";
import type { SoundId } from "../audio/soundManifest";
import { uiIntent } from "../contextMenu";
import { CSS_BUDGET_BYTES, sanitizeUserCss } from "../customTheme";
import { SAFE_MODE_EVENT, SAFE_MODE_KEY } from "../cssBoot";
import { lookOwner, lookTurn, onLook, ownName, readOwn, recall, writeOwn } from "../look";
import { guardView, modsVerified, watchMods } from "../mods/guardWatch";
import { limitChannels } from "../mods/limiter";
import { heldRevoked, marketRegistry, wearsRevoked } from "../mods/marketRegistry";
import { revocationReason } from "../mods/marketText";
import { MOD_ERROR_TEXT, soundLimits, verifyArchive } from "../mods/modFormat";
import type { VerifiedMod, VerifiedSound } from "../mods/modFormat";
import { modsTab } from "../mods/modsTab";
import { SHOWN_ZONE, pluginCssValid, sensitiveScreenShown, setPluginCss, themeCssBytes } from "../safeMode";
import { richOf } from "../sharedActions";
import { app } from "../store";
import { pushToast } from "../toasts";
import {
  CALLS_PER_SECOND_MAX,
  FRAME_PERMISSIONS,
  SANDBOX_ATTRIBUTE,
  sandboxUrl,
  CALL_WINDOW_MS,
  COMMANDS_MAX,
  EVENT_PERMISSIONS,
  HEARTBEAT_MS,
  Heartbeat,
  KV_PREFIX,
  LOAD_LIMIT_MS,
  Meter,
  STORAGE_MAX_BYTES,
  TOASTS_MAX,
  TOAST_WINDOW_MS,
  VIOLATION_TEXT,
  admit,
  crashVerdict,
  exactBytes,
  kvBytes,
  newToken,
  readFrame,
  readInbound,
} from "./bridge";
import type { Call, CrashBook, Violation } from "./bridge";
import { crashReason, leaveRun, markPlugin, pluginsBeforeCrash, settleCrash } from "./pageCrash";
import { loadPlugins, pluginsState, readArchive, setStatus, storedPlugins, PLUGINS_REVISION_KEY } from "./pluginStore";
import type { PluginMeta } from "./pluginStore";
import {
  JOURNAL_MAX,
  REPLIES_MAX,
  pluginCommands,
  pluginHealth,
  pluginJournal,
  pluginReplies,
  setActionSink,
  sidebarPanels,
  statusBadges,
  toolbarButtons,
} from "./surfaces";
import type { ActionSurface, Health, JournalEntry, Owned, Watch } from "./surfaces";

const INVOCATION_TTL_MS = 5 * 60_000;
const HEALTH_REFRESH_MS = 1_000;
const HOSTS_ID = "rcord-plugin-hosts";
const CRASH_NAMES_MAX = 3;
const UNSAVED_QUARANTINE = "mais seulement jusqu'au prochain rechargement, car cet appareil n'a pas pu enregistrer la quarantaine";

type Invocation = { conversation: string; command: string; at: number };

type Host = {
  meta: PluginMeta;
  mod: VerifiedMod;
  token: string;
  frame: HTMLIFrameElement;
  ready: boolean;
  loadTimer: ReturnType<typeof setTimeout> | null;
  beat: Heartbeat;
  calls: Meter;
  toasts: Meter;
  css: string;
  sounds: Map<SoundId, SoundOverride>;
  commands: Set<string>;
  invocations: Map<string, Invocation>;
};

const hosts = new Map<string, Host>();
const crashes = new Map<string, CrashBook>();
const barred = new Set<string>();
const lastEvents = new Map<string, string>();
const slots = new Map<HTMLElement, ReturnType<typeof mount>>();
let booted = false;
let userId: string | null = null;
let ticker: ReturnType<typeof setInterval> | null = null;
let slotObserver: MutationObserver | null = null;
let slotFrame = 0;
let syncing: Promise<void> | null = null;
let resyncWanted = false;
let crashHandled = false;

function safeMode(): boolean {
  return recall(SAFE_MODE_KEY) === "1";
}

function journal(pluginId: string, method: string, outcome: JournalEntry["outcome"], detail: string): void {
  pluginJournal.update((all) => {
    const list = [...(all[pluginId] ?? []), { at: Date.now(), method, outcome, detail: detail.slice(0, 160) }];
    return { ...all, [pluginId]: list.slice(-JOURNAL_MAX) };
  });
}

function setHealth(pluginId: string, patch: Partial<Health>): void {
  pluginHealth.update((all) => {
    const current: Health = all[pluginId] ?? { watch: "stopped", since: Date.now(), answeredAt: null, calls: 0, refused: 0, restarts: 0 };
    const watch: Watch = patch.watch ?? current.watch;
    return { ...all, [pluginId]: { ...current, ...patch, since: watch !== current.watch ? Date.now() : current.since } };
  });
}

function hostsBox(): HTMLElement {
  const existing = document.getElementById(HOSTS_ID);
  if (existing !== null) {
    return existing;
  }
  const box = document.createElement("div");
  box.id = HOSTS_ID;
  box.hidden = true;
  box.setAttribute("aria-hidden", "true");
  document.body.append(box);
  return box;
}

function post(host: Host, message: unknown): void {
  host.frame.contentWindow?.postMessage(`${host.token}m${JSON.stringify(message)}`, "*");
}

function respond(host: Host, id: number, ok: boolean, value: unknown): void {
  post(host, ok ? { type: "response", id, ok, result: value ?? null } : { type: "response", id, ok, error: value });
}

function refuse(host: Host, id: number | null, method: string, code: string, message: string): void {
  setHealth(host.meta.id, { refused: (get(pluginHealth)[host.meta.id]?.refused ?? 0) + 1 });
  journal(host.meta.id, method, "refused", message);
  if (id !== null) {
    respond(host, id, false, { code, message });
  }
}

function sendEvent(host: Host, event: string, data: unknown): void {
  const permission = EVENT_PERMISSIONS[event];
  if (permission !== undefined && !host.meta.granted.includes(permission)) {
    return;
  }
  if (host.ready) {
    post(host, { type: "event", event, data });
  }
}

function eventData(): Record<string, unknown> {
  const state = get(app);
  const own = state.user === null ? [] : richOf(state, state.user.id).activities;
  return {
    voice: { connected: state.voice.connected, muted: state.voice.muted, deafened: state.voice.deafened },
    presence: { status: state.selfStatus },
    activity: { activities: own.map((activity) => ({ kind: activity.kind, name: activity.name })) },
    ui: { visible: document.visibilityState === "visible", scheme: get(appearance).theme === "light" ? "light" : "dark" },
  };
}

function broadcastEvents(force: Host | null): void {
  const data = eventData();
  for (const [event, value] of Object.entries(data)) {
    const text = JSON.stringify(value);
    const changed = lastEvents.get(event) !== text;
    lastEvents.set(event, text);
    for (const host of force === null ? hosts.values() : [force]) {
      if (changed || force !== null) {
        sendEvent(host, event, value);
      }
    }
  }
}

function withoutPlugin<T extends { pluginId: string }>(list: T[], pluginId: string): T[] {
  return list.filter((entry) => entry.pluginId !== pluginId);
}

function owned<T extends object>(host: Host, value: T): Owned<T> {
  return { ...value, pluginId: host.meta.id, pluginName: host.meta.name };
}

function refreshSounds(): void {
  const merged = new Map<SoundId, SoundOverride>();
  for (const host of hosts.values()) {
    for (const [sound, override] of host.sounds) {
      merged.set(sound, override);
    }
  }
  setPluginSoundOverrides(merged);
}

function pluginCssBytes(except: string | null): number {
  let total = 0;
  for (const host of hosts.values()) {
    if (host.meta.id !== except) {
      total += exactBytes(host.css);
    }
  }
  return total;
}

function refreshCss(): boolean {
  return setPluginCss(
    [...hosts.values()]
      .map((host) => host.css)
      .filter((css) => css !== "")
      .join("\n"),
  );
}

function clearSurfaces(pluginId: string): void {
  toolbarButtons.update((list) => withoutPlugin(list, pluginId));
  sidebarPanels.update((list) => withoutPlugin(list, pluginId));
  statusBadges.update((list) => withoutPlugin(list, pluginId));
  pluginCommands.update((list) => withoutPlugin(list, pluginId));
  pluginReplies.update((list) => withoutPlugin(list, pluginId));
}

function destroy(host: Host, marked = false): void {
  if (hosts.get(host.meta.id) !== host) {
    return;
  }
  hosts.delete(host.meta.id);
  if (!marked) {
    markPlugin(host.meta.id, null);
  }
  if (host.loadTimer !== null) {
    clearTimeout(host.loadTimer);
  }
  host.frame.remove();
  clearSurfaces(host.meta.id);
  if (host.sounds.size > 0) {
    refreshSounds();
  }
  if (host.css !== "") {
    refreshCss();
  }
  if (hosts.size === 0 && ticker !== null) {
    clearInterval(ticker);
    ticker = null;
  }
}

function openPluginSettings(): void {
  modsTab.set("plugins");
  uiIntent.set({ kind: "account", section: "custom-css" });
}

async function quarantine(host: Host, violation: Violation): Promise<void> {
  if (hosts.get(host.meta.id) !== host) {
    return;
  }
  const reason = `rcord l'a arrêté : ${VIOLATION_TEXT[violation]}.`;
  destroy(host, true);
  barred.add(host.meta.id);
  journal(host.meta.id, "watchdog", "violation", reason);
  setHealth(host.meta.id, { watch: "stopped" });
  const saved = await setStatus(host.meta.id, "quarantined", reason).then(
    () => true,
    () => false,
  );
  if (saved) {
    barred.delete(host.meta.id);
  }
  markPlugin(host.meta.id, null);
  pushToast({
    title: "Plugin mis en quarantaine",
    body: `${reason} Il reste désactivé, ${saved ? "même après un redémarrage, jusqu'à ce que vous le relanciez" : UNSAVED_QUARANTINE}.`,
    plugin: { name: host.meta.name, id: host.meta.id },
    tone: "event",
    action: { label: "Gérer les plugins", testid: "plugin-quarantine-manage", run: openPluginSettings },
  }, 15_000);
}

async function quarantineAfterCrash(): Promise<void> {
  const turn = lookTurn;
  const before = await pluginsBeforeCrash();
  if (get(pluginsState).error !== null || turn !== lookTurn || lookOwner() === null) {
    return;
  }
  const suspects = storedPlugins().filter((meta) => meta.status === "active" && before[meta.id] === meta.sha256);
  const reason = crashReason(suspects.length);
  for (const meta of suspects) {
    barred.add(meta.id);
    journal(meta.id, "watchdog", "violation", reason);
    await setStatus(meta.id, "quarantined", reason).then(
      () => barred.delete(meta.id),
      () => undefined,
    );
  }
  if (turn !== lookTurn) {
    return;
  }
  crashHandled = true;
  settleCrash();
  if (suspects.length > 0) {
    announceCrash(suspects, suspects.every((meta) => !barred.has(meta.id)));
  }
}

function announceCrash(suspects: PluginMeta[], saved: boolean): void {
  const alone = suspects.length === 1;
  const shown = suspects.slice(0, CRASH_NAMES_MAX);
  const more = suspects.length - shown.length;
  const listed = (values: string[]): string => values.join(", ") + (more > 0 ? ` et ${more} de plus` : "");
  const lasting = `même après un redémarrage, jusqu'à ce que vous ${alone ? "le relanciez" : "les relanciez. Relancez-les un par un pour trouver celui qui fait planter la page"}`;
  const until = saved ? lasting : UNSAVED_QUARANTINE;
  pushToast({
    title: alone ? "Plugin mis en quarantaine" : "Plugins mis en quarantaine",
    body: alone
      ? `${crashReason(1)} Il reste désactivé, ${until}.`
      : `La page a planté pendant que ces ${suspects.length} plugins tournaient. Rien ne dit lequel est en cause, rcord les a donc tous arrêtés. Ils restent désactivés, ${until}.`,
    plugin: { name: listed(shown.map((meta) => meta.name)), id: listed(shown.map((meta) => meta.id)) },
    tone: "event",
    action: { label: "Gérer les plugins", testid: "plugin-quarantine-manage", run: openPluginSettings },
  }, 15_000);
}

function crashed(host: Host, detail: string): void {
  const verdict = crashVerdict(crashes.get(host.meta.id) ?? { count: 0, at: 0 }, Date.now());
  crashes.set(host.meta.id, verdict.book);
  journal(host.meta.id, "watchdog", "violation", `erreur non rattrapée : ${detail}`);
  if (verdict.quarantine) {
    void quarantine(host, "crash");
    return;
  }
  const meta = host.meta;
  destroy(host);
  setHealth(meta.id, { restarts: (get(pluginHealth)[meta.id]?.restarts ?? 0) + 1 });
  void startHost(meta);
}

function tick(): void {
  const now = Date.now();
  const visible = document.visibilityState === "visible";
  for (const host of [...hosts.values()]) {
    if (!host.ready) {
      continue;
    }
    if (host.beat.blocked(now, visible)) {
      void quarantine(host, "blocked");
      continue;
    }
    if (visible) {
      post(host, { type: "ping", n: host.beat.ping(now) });
    }
  }
}

function ensureTicker(): void {
  if (ticker === null) {
    ticker = setInterval(tick, HEARTBEAT_MS);
  }
}

function soundFile(mod: VerifiedMod, path: string): VerifiedSound | null {
  return mod.sounds.find((sound) => sound.path === path) ?? null;
}

function shapeLimited(buffer: EngineBuffer): void {
  if (buffer.getChannelData === undefined || buffer.numberOfChannels === undefined) {
    return;
  }
  const channels: Float32Array[] = [];
  for (let index = 0; index < buffer.numberOfChannels; index += 1) {
    channels.push(buffer.getChannelData(index));
  }
  limitChannels(channels, buffer.sampleRate ?? 48_000);
}

function overrideSound(host: Host, sound: string, path: string): string | null {
  if (!Object.hasOwn(SOUND_MANIFEST, sound)) {
    return "son inconnu de rcord";
  }
  const file = soundFile(host.mod, path);
  if (file === null) {
    return "ce fichier n'est pas un son embarqué dans le plugin";
  }
  const limits = soundLimits([sound]);
  if (file.bytes.length > limits.bytes || file.duration > limits.seconds) {
    return `son trop long ou trop lourd pour ${sound}`;
  }
  host.sounds.set(sound as SoundId, { packId: `plugin:${host.meta.id}:${path}`, bytes: file.bytes.slice().buffer, shape: shapeLimited });
  refreshSounds();
  return null;
}

function applyPluginCss(host: Host, css: string): string | null {
  const clean = sanitizeUserCss(css);
  if (clean.issues.length > 0) {
    return `CSS refusé : ${clean.issues[0].message}`;
  }
  if (themeCssBytes() + pluginCssBytes(host.meta.id) + exactBytes(clean.css) > CSS_BUDGET_BYTES) {
    return "CSS refusé : thèmes et plugins dépasseraient 256 Ko au total";
  }
  if (!pluginCssValid(clean.css)) {
    return "CSS refusé : feuille rejetée par la garde des zones protégées";
  }
  const previous = host.css;
  host.css = clean.css;
  if (!refreshCss()) {
    host.css = previous;
    refreshCss();
    return "CSS refusé : feuille rejetée par la garde des zones protégées";
  }
  return null;
}

function protectedZoneShown(): boolean {
  return sensitiveScreenShown() || document.querySelector(SHOWN_ZONE) !== null;
}

function kvRead(host: Host): Record<string, string> {
  const raw = readOwn(`${KV_PREFIX}${host.meta.id}`);
  if (raw === null) {
    return {};
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return {};
    }
    return Object.fromEntries(Object.entries(parsed).filter((entry): entry is [string, string] => typeof entry[1] === "string"));
  } catch {
    return {};
  }
}

function perform(host: Host, id: number, call: Call): void {
  const fail = (message: string): void => refuse(host, id, call.method, "refused", message);
  const done = (result: unknown = null): void => {
    journal(host.meta.id, call.method, "ok", "");
    respond(host, id, true, result);
  };
  switch (call.method) {
    case "ui.setToolbarButton":
      toolbarButtons.update((list) => [...withoutPlugin(list, host.meta.id), owned(host, call.params)]);
      return done();
    case "ui.clearToolbarButton":
      toolbarButtons.update((list) => withoutPlugin(list, host.meta.id));
      return done();
    case "ui.setPanel":
      sidebarPanels.update((list) => [...withoutPlugin(list, host.meta.id), owned(host, call.params)]);
      return done();
    case "ui.clearPanel":
      sidebarPanels.update((list) => withoutPlugin(list, host.meta.id));
      return done();
    case "ui.setBadge":
      statusBadges.update((list) => [...withoutPlugin(list, host.meta.id), owned(host, call.params)]);
      return done();
    case "ui.clearBadge":
      statusBadges.update((list) => withoutPlugin(list, host.meta.id));
      return done();
    case "commands.register": {
      const taken = get(pluginCommands).find((command) => command.name === call.params.name);
      if (taken !== undefined && taken.pluginId !== host.meta.id) {
        return fail(`/${call.params.name} est déjà fournie par le plugin d'identifiant ${taken.pluginId}`);
      }
      if (taken === undefined && host.commands.size >= COMMANDS_MAX) {
        return fail(`${COMMANDS_MAX} commandes au plus par plugin`);
      }
      host.commands.add(call.params.name);
      pluginCommands.update((list) => [
        ...list.filter((command) => command.name !== call.params.name),
        { name: call.params.name, description: call.params.description, pluginId: host.meta.id, pluginName: host.meta.name },
      ]);
      return done();
    }
    case "commands.unregister":
      host.commands.delete(call.params.name);
      pluginCommands.update((list) => list.filter((command) => !(command.name === call.params.name && command.pluginId === host.meta.id)));
      return done();
    case "commands.reply": {
      const invocation = host.invocations.get(call.params.invocation);
      if (invocation === undefined || Date.now() - invocation.at > INVOCATION_TTL_MS) {
        return fail("invocation inconnue ou expirée");
      }
      const reply = {
        key: call.params.invocation,
        conversation: invocation.conversation,
        pluginId: host.meta.id,
        pluginName: host.meta.name,
        command: invocation.command,
        text: call.params.text,
        tree: call.params.tree,
        at: Date.now(),
      };
      pluginReplies.update((list) => [...list.filter((entry) => entry.key !== reply.key), reply].slice(-REPLIES_MAX));
      return done();
    }
    case "storage.get":
      return done(kvRead(host)[call.params.key] ?? null);
    case "storage.keys":
      return done(Object.keys(kvRead(host)));
    case "storage.set":
    case "storage.remove": {
      const entries = kvRead(host);
      if (call.method === "storage.set") {
        entries[call.params.key] = call.params.value;
      } else {
        delete entries[call.params.key];
      }
      if (kvBytes(entries) > STORAGE_MAX_BYTES) {
        return fail("mémoire locale pleine : 64 Ko au plus par plugin");
      }
      if (!writeOwn(`${KV_PREFIX}${host.meta.id}`, Object.keys(entries).length === 0 ? null : JSON.stringify(entries))) {
        return fail("le stockage du navigateur refuse l'écriture");
      }
      return done();
    }
    case "notify.toast":
      if (!host.toasts.allow(Date.now())) {
        return fail("3 notifications au plus toutes les 10 secondes");
      }
      if (protectedZoneShown()) {
        return done();
      }
      pushToast({ title: "Notification d'un plugin", body: call.params.text, tone: "info", action: null, plugin: { name: host.meta.name, id: host.meta.id } }, 6_000);
      return done();
    case "sounds.override": {
      const problem = overrideSound(host, call.params.sound, call.params.file);
      return problem === null ? done() : fail(problem);
    }
    case "sounds.reset":
      if (host.sounds.delete(call.params.sound as SoundId)) {
        refreshSounds();
      }
      return done();
    case "theme.setCss": {
      const problem = applyPluginCss(host, call.params.css);
      return problem === null ? done() : fail(problem);
    }
    case "theme.clearCss":
      host.css = "";
      refreshCss();
      return done();
  }
}

function hostOf(source: MessageEventSource | null): Host | null {
  if (source === null) {
    return null;
  }
  for (const host of hosts.values()) {
    if (host.frame.contentWindow === source) {
      return host;
    }
  }
  return null;
}

function onMessage(event: MessageEvent): void {
  const host = hostOf(event.source);
  if (host === null) {
    return;
  }
  const checked = readFrame(event.data, host.token, event.origin, true);
  if (!checked.ok) {
    if (checked.violation !== null) {
      void quarantine(host, checked.violation);
    }
    return;
  }
  if (checked.frame.kind === "c") {
    crashed(host, checked.frame.payload);
    return;
  }
  const inbound = readInbound(checked.frame.payload, host.meta.granted);
  const now = Date.now();
  const admission = admit(inbound, host.beat, host.ready, now);
  if (admission === "pong") {
    const health = get(pluginHealth)[host.meta.id];
    if (health === undefined || health.answeredAt === null || now - health.answeredAt > HEALTH_REFRESH_MS) {
      setHealth(host.meta.id, { answeredAt: now });
    }
    return;
  }
  if (admission === "ready") {
    markReady(host);
    return;
  }
  if (!host.calls.allow(now)) {
    void quarantine(host, "rate");
    return;
  }
  setHealth(host.meta.id, { calls: (get(pluginHealth)[host.meta.id]?.calls ?? 0) + 1 });
  if (inbound.kind === "call") {
    perform(host, inbound.id, inbound);
    return;
  }
  if (inbound.kind === "refused") {
    refuse(host, inbound.id, inbound.code === "unknown-method" ? "inconnue" : "appel", inbound.code, inbound.message);
    return;
  }
  refuse(host, null, "battement", "schema", inbound.kind === "pong" ? "réponse au battement sans battement en attente" : "annonce de démarrage répétée");
}

function markReady(host: Host): void {
  host.ready = true;
  if (host.loadTimer !== null) {
    clearTimeout(host.loadTimer);
    host.loadTimer = null;
  }
  host.beat.resume(Date.now());
  setHealth(host.meta.id, { watch: "running", answeredAt: Date.now() });
  if (host.meta.granted.includes("theme:css") && host.mod.styles.length > 0) {
    const problem = applyPluginCss(host, host.mod.styles.map((style) => style.css).join("\n"));
    if (problem !== null) {
      journal(host.meta.id, "theme.setCss", "refused", problem);
    }
  }
  if (host.meta.granted.includes("sounds:override")) {
    for (const [sound, path] of Object.entries(host.mod.manifest.sounds)) {
      const problem = overrideSound(host, sound, path);
      if (problem !== null) {
        journal(host.meta.id, "sounds.override", "refused", problem);
      }
    }
  }
  broadcastEvents(host);
  ensureTicker();
}

function startRefusal(meta: PluginMeta): Promise<unknown> | null {
  if (hosts.has(meta.id)) {
    return Promise.resolve();
  }
  const stored = storedPlugins().find((plugin) => plugin.id === meta.id);
  const current = stored?.status === "active" && signature(stored) === signature(meta);
  if (!current || userId === null || safeMode() || !crashHandled || barred.has(meta.id)) {
    setHealth(meta.id, { watch: "stopped" });
    return Promise.resolve();
  }
  const revoked = heldRevoked("plugin", meta.id, meta.name, meta.sha256);
  if (revoked !== null) {
    setHealth(meta.id, { watch: "stopped" });
    return setStatus(meta.id, "quarantined", revocationReason(revoked.reason)).catch(() => null);
  }
  if (!modsVerified()) {
    setHealth(meta.id, { watch: "unchecked" });
    return Promise.resolve();
  }
  return null;
}

async function startHost(meta: PluginMeta): Promise<void> {
  const turn = lookTurn;
  const early = startRefusal(meta);
  if (early !== null) {
    await early;
    return;
  }
  setHealth(meta.id, { watch: "starting" });
  let mod: VerifiedMod | null = null;
  try {
    const archive = await readArchive(meta.id);
    const verdict = archive === null ? null : await verifyArchive(archive, { css: (css) => sanitizeUserCss(css).issues.map((issue) => issue.kind), soundIds: new Set(Object.keys(SOUND_MANIFEST)) });
    if (verdict !== null && !verdict.ok) {
      journal(meta.id, "chargement", "refused", MOD_ERROR_TEXT[verdict.code]);
    }
    mod = verdict !== null && verdict.ok && verdict.mod.sha256 === meta.sha256 && verdict.mod.code !== null ? verdict.mod : null;
  } catch {
    mod = null;
  }
  if (turn !== lookTurn) {
    return;
  }
  const late = startRefusal(meta);
  if (late !== null) {
    await late;
    return;
  }
  if (mod === null || mod.code === null) {
    setHealth(meta.id, { watch: "stopped" });
    await setStatus(meta.id, "paused", "Archive locale endommagée ou modifiée : réimportez le plugin.").catch(() => null);
    return;
  }
  const frame = document.createElement("iframe");
  frame.setAttribute("sandbox", SANDBOX_ATTRIBUTE);
  frame.setAttribute("allow", FRAME_PERMISSIONS);
  frame.setAttribute("referrerpolicy", "no-referrer");
  frame.setAttribute("title", `Plugin isolé ${meta.id}`);
  frame.setAttribute("tabindex", "-1");
  frame.dataset.pluginId = meta.id;
  frame.dataset.testid = "plugin-sandbox-frame";
  const host: Host = {
    meta,
    mod,
    token: newToken((bytes) => crypto.getRandomValues(bytes)),
    frame,
    ready: false,
    loadTimer: null,
    beat: new Heartbeat(Date.now()),
    calls: new Meter(CALLS_PER_SECOND_MAX, CALL_WINDOW_MS),
    toasts: new Meter(TOASTS_MAX, TOAST_WINDOW_MS),
    css: "",
    sounds: new Map(),
    commands: new Set(),
    invocations: new Map(),
  };
  const code = mod.code;
  frame.addEventListener("load", () => {
    if (hosts.get(meta.id) !== host || host.ready) {
      return;
    }
    frame.contentWindow?.postMessage(`${host.token}i${JSON.stringify({ code, info: { id: meta.id, name: meta.name, version: meta.version, permissions: meta.granted } })}`, "*");
  });
  host.loadTimer = setTimeout(() => {
    if (hosts.get(meta.id) === host && !host.ready) {
      destroy(host);
      journal(meta.id, "chargement", "refused", "le bac à sable n'a pas répondu (hors ligne ou route /plugin-sandbox absente)");
      setHealth(meta.id, { watch: "waiting" });
    }
  }, LOAD_LIMIT_MS);
  hosts.set(meta.id, host);
  markPlugin(meta.id, meta.sha256);
  frame.src = sandboxUrl(window.location);
  hostsBox().append(frame);
}

function stopHost(id: string): void {
  const host = hosts.get(id);
  if (host !== undefined) {
    destroy(host);
  }
  setHealth(id, { watch: "stopped" });
}

export function stopAllPlugins(): void {
  for (const id of [...hosts.keys()]) {
    stopHost(id);
  }
}

function signature(meta: PluginMeta): string {
  return `${meta.sha256}|${meta.granted.join(",")}|${meta.status}`;
}

export function syncPlugins(force = false): Promise<void> {
  if (syncing !== null) {
    resyncWanted = true;
    return syncing;
  }
  syncing = (async () => {
    await loadPlugins(force);
    if (!crashHandled) {
      await quarantineAfterCrash();
    }
    const plugins = storedPlugins();
    const wanted = new Map(plugins.filter((meta) => meta.status === "active" && userId !== null && !safeMode()).map((meta) => [meta.id, meta]));
    for (const [id, host] of [...hosts]) {
      const next = wanted.get(id);
      if (next === undefined || signature(next) !== signature(host.meta)) {
        stopHost(id);
      }
    }
    for (const meta of plugins) {
      if (!wanted.has(meta.id)) {
        if (meta.status !== "active") {
          barred.delete(meta.id);
        }
        const health = get(pluginHealth)[meta.id];
        if (health === undefined || health.watch !== "stopped") {
          setHealth(meta.id, { watch: "stopped" });
        }
      }
    }
    for (const meta of wanted.values()) {
      if (!hosts.has(meta.id) && get(pluginHealth)[meta.id]?.watch !== "waiting") {
        await startHost(meta);
      }
    }
  })().finally(() => {
    syncing = null;
    if (resyncWanted) {
      resyncWanted = false;
      void syncPlugins(true);
    }
  });
  return syncing;
}

export function forgetCrashes(id: string): void {
  crashes.delete(id);
  barred.delete(id);
}

export function retryPlugin(id: string): Promise<void> {
  setHealth(id, { watch: "stopped" });
  return syncPlugins(true);
}

export type CommandOutcome = { ok: true } | { ok: false; message: string };

export function invokeCommand(name: string, args: string, conversation: string): CommandOutcome {
  const command = get(pluginCommands).find((entry) => entry.name === name);
  const host = command === undefined ? undefined : hosts.get(command.pluginId);
  if (command === undefined || host === undefined || !host.ready) {
    return { ok: false, message: `Aucun plugin actif ne fournit /${name} : rien n'a été envoyé.` };
  }
  const invocation = Array.from(crypto.getRandomValues(new Uint8Array(8)), (byte) => byte.toString(16).padStart(2, "0")).join("");
  const now = Date.now();
  for (const [key, entry] of host.invocations) {
    if (now - entry.at > INVOCATION_TTL_MS) {
      host.invocations.delete(key);
    }
  }
  host.invocations.set(invocation, { conversation, command: name, at: now });
  journal(host.meta.id, "commande", "ok", `/${name}`);
  post(host, { type: "event", event: "command", data: { invocation, name, args } });
  return { ok: true };
}

function dispatchAction(pluginId: string, surface: ActionSurface, actionId: string, checked: boolean | null): void {
  const host = hosts.get(pluginId);
  if (host === undefined || !host.ready) {
    return;
  }
  post(host, { type: "event", event: "action", data: { surface, actionId, checked } });
}

function scanSlots(): void {
  slotFrame = 0;
  for (const [element, component] of [...slots]) {
    if (!element.isConnected) {
      void unmount(component);
      slots.delete(element);
    }
  }
  for (const element of document.querySelectorAll<HTMLElement>("[data-plugin-slot]")) {
    const kind = element.dataset.pluginSlot;
    if (slots.has(element) || (kind !== "toolbar" && kind !== "sidebar" && kind !== "badge" && kind !== "replies")) {
      continue;
    }
    slots.set(element, mount(PluginSlot, { target: element, props: { kind, element } }));
  }
}

function watchSlots(): void {
  if (slotObserver !== null) {
    return;
  }
  slotObserver = new MutationObserver(() => {
    if (slotFrame === 0) {
      slotFrame = requestAnimationFrame(scanSlots);
    }
  });
  slotObserver.observe(document.body, { childList: true, subtree: true });
  slotFrame = requestAnimationFrame(scanSlots);
}

function onSafeMode(): void {
  if (safeMode()) {
    stopAllPlugins();
  } else {
    void syncPlugins(true);
  }
}

function onStorage(event: StorageEvent): void {
  if (event.key === ownName(PLUGINS_REVISION_KEY) || event.key === SAFE_MODE_KEY) {
    void syncPlugins(true);
  }
}

function changeOwner(): void {
  stopAllPlugins();
  leaveRun();
  crashHandled = false;
  crashes.clear();
  barred.clear();
  lastEvents.clear();
  pluginHealth.set({});
  pluginJournal.set({});
  void syncPlugins(true);
}

export function bootPlugins(): void {
  if (booted) {
    return;
  }
  booted = true;
  setActionSink(dispatchAction);
  onLook(changeOwner);
  window.addEventListener("message", onMessage);
  window.addEventListener(SAFE_MODE_EVENT, onSafeMode);
  window.addEventListener("storage", onStorage);
  document.addEventListener("visibilitychange", () => broadcastEvents(null));
  watchSlots();
  appearance.subscribe(() => broadcastEvents(null));
  app.subscribe((state) => {
    const next = state.user?.id ?? null;
    if (next !== userId) {
      userId = next;
      stopAllPlugins();
      lastEvents.clear();
      if (next !== null) {
        void syncPlugins(true);
      }
      return;
    }
    if (hosts.size > 0) {
      broadcastEvents(null);
    }
  });
  let verified = false;
  guardView.subscribe((view) => {
    if (view.verified && !verified) {
      void syncPlugins(true);
    }
    verified = view.verified;
  });
  marketRegistry.subscribe(() => {
    for (const host of [...hosts.values()].filter((entry) => wearsRevoked("plugin", [entry.meta]))) {
      stopHost(host.meta.id);
    }
  });
  watchMods("plugin");
}
