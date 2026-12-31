import { get } from "svelte/store";
import { ApiError, idSegment, request, updateStatus } from "./apiAll";
import type { DmMessage, Id } from "./apiAll";
import { displayNow } from "./displayPrefs";
import { localeTag } from "./format";
import { PLAIN_CONTEXT, parseMessage } from "./markdown";
import { nativeDialog } from "./nativeDialog";
import {
  CLIENT_VERSION,
  allowedInSecret,
  chatText,
  clipChars,
  diagnosticsFields,
  diagnosticsReport,
  makePassword,
  noteContent,
  parseNative,
  parseNote,
  parsePassword,
  parseStatus,
  plainText,
  routeCommand as baseRoute,
} from "./natives";
import type { DiagnosticsInput, NativeBinding, NativeRoute } from "./natives";
import { SAFE_MODE_KEY } from "./cssBoot";
import { commandOf } from "./plugins/bridge";
import { DESKTOP } from "./platform";
import { SYSTEM, SYSTEM_LABELS } from "./system";
import { app, setPresenceStatus } from "./store";
import { gatewayLatency, richOf } from "./sharedActions";
import { instanceStatus } from "./systemApi";
import { formatTimestamp } from "./timestamps";
import { pushToast } from "./toasts";

export { keptBinding } from "./natives";

export function routeCommand(content: string, binding: NativeBinding | null): NativeRoute {
  return binding?.kind !== "app" && commandOf(content) !== null ? "native" : baseRoute(content, binding);
}

export type NativeContext = { channelId: Id | null; dmId: Id | null };

export type NativeOutcome = { kind: "none" } | { kind: "handled" } | { kind: "send"; content: string } | { kind: "error"; message: string };

const CONFIRM_MS = 4_000;
const PRESENCE_LABELS: Readonly<Record<string, string>> = { online: "En ligne", idle: "Absent", dnd: "Ne pas déranger", offline: "Invisible" };

let cspViolations = 0;

if (typeof document !== "undefined") {
  document.addEventListener("securitypolicyviolation", () => {
    cspViolations += 1;
  });
}

function readerLocale(): string {
  return localeTag(displayNow().locale);
}

export function secureRandom(): number {
  const buffer = new Uint32Array(1);
  crypto.getRandomValues(buffer);
  return buffer[0] / 4_294_967_296;
}

function secretHere(context: NativeContext): boolean {
  return context.dmId !== null && get(app).dms.some((channel) => channel.id === context.dmId && channel.is_encrypted === true);
}

function refusal(failure: unknown, fallback: string): string {
  if (failure instanceof ApiError && failure.status === 429) {
    return "Trop d'envois : réessayez dans quelques secondes.";
  }
  if (failure instanceof ApiError && failure.status === 0) {
    return "Serveur injoignable : vérifiez votre connexion puis réessayez.";
  }
  return fallback;
}

async function statusCommand(args: string): Promise<NativeOutcome> {
  const parsed = parseStatus(args);
  if (!parsed.ok) {
    return { kind: "error", message: parsed.error };
  }
  const state = get(app);
  const status = parsed.status;
  if (status.kind === "show") {
    const custom = state.user === null ? null : richOf(state, state.user.id).customStatus;
    const expires = custom?.expires_at ?? null;
    const text = custom?.text ?? "";
    pushToast({
      title: `Présence : ${PRESENCE_LABELS[state.selfStatus] ?? "inconnue"}`,
      body: text === ""
        ? "Aucun statut personnalisé. Exemples : /status En réunion 1h, /status occupé, /status off."
        : `Statut personnalisé : ${plainText(text)}${expires === null ? "" : `, expire ${formatTimestamp(expires, "R", Date.now(), { locale: readerLocale() })}`}.`,
      tone: "info",
      action: null,
    });
    return { kind: "handled" };
  }
  if (status.kind === "presence") {
    setPresenceStatus(status.status);
    pushToast({ title: "Présence mise à jour", body: `Vous êtes maintenant ${status.label}.`, tone: "info", action: null }, CONFIRM_MS);
    return { kind: "handled" };
  }
  try {
    if (status.kind === "clear") {
      await updateStatus({ custom_status: null });
      pushToast({ title: "Statut effacé", body: "Votre statut personnalisé a été retiré.", tone: "info", action: null }, CONFIRM_MS);
      return { kind: "handled" };
    }
    const expires = status.durationSecs === null ? null : Math.floor(Date.now() / 1000) + status.durationSecs;
    await updateStatus({ custom_status: { text: status.text, emoji: null, expires_at: expires } });
    pushToast({
      title: "Statut mis à jour",
      body: expires === null ? plainText(status.text) : `${plainText(status.text)}, jusqu'à ${formatTimestamp(expires, "t", Date.now(), { locale: readerLocale() })}`,
      tone: "info",
      action: null,
    }, CONFIRM_MS);
    return { kind: "handled" };
  } catch (failure) {
    const fallback = failure instanceof ApiError && failure.status === 400 ? "Le serveur a refusé ce statut." : "Le statut n'a pas pu être changé.";
    return { kind: "error", message: refusal(failure, fallback) };
  }
}

async function noteCommand(context: NativeContext, args: string): Promise<NativeOutcome> {
  const parsed = parseNote(args);
  if (!parsed.ok) {
    return { kind: "error", message: parsed.error };
  }
  try {
    const { ensureSavedNotes, openSavedNotes } = await import("./savedNotes");
    const notes = await ensureSavedNotes();
    if (notes === null) {
      return { kind: "error", message: "Messages enregistrés n'a pas pu être ouvert : la note n'est pas enregistrée." };
    }
    await request<DmMessage>("POST", `/dms/${idSegment(notes.id)}/messages`, { content: noteContent(parsed.text, context.channelId) });
    pushToast({
      title: "Note enregistrée",
      body: `Rangée dans Messages enregistrés : ${plainText(clipChars(parsed.text, 120))}`,
      tone: "info",
      action: { label: "Ouvrir", testid: "native-note-open", run: () => void openSavedNotes() },
    });
    return { kind: "handled" };
  } catch (failure) {
    return { kind: "error", message: refusal(failure, "Le serveur a refusé la note.") };
  }
}

export function openPassword(length: number, symbols: boolean): void {
  nativeDialog.set({ kind: "password", secret: makePassword(length, symbols, secureRandom), length, symbols });
}

function passwordCommand(args: string): NativeOutcome {
  const parsed = parsePassword(args);
  if (!parsed.ok) {
    return { kind: "error", message: parsed.error };
  }
  openPassword(parsed.length, parsed.symbols);
  return { kind: "handled" };
}

async function microphoneState(): Promise<string> {
  try {
    const permissions = navigator.permissions;
    if (permissions === undefined) {
      return "permission inconnue";
    }
    const status = await permissions.query({ name: "microphone" as PermissionName });
    return status.state === "granted" ? "autorisé" : status.state === "denied" ? "refusé" : "à demander";
  } catch {
    return "permission inconnue";
  }
}

function cspState(): string {
  const meta = document.querySelector('meta[http-equiv="Content-Security-Policy"]');
  const origin = meta !== null ? "balise de la page" : DESKTOP ? "en-têtes de l'application" : "en-têtes du serveur";
  return cspViolations === 0 ? `active (${origin}), aucune violation relevée` : `active (${origin}), ${cspViolations} violation(s) bloquée(s)`;
}

export async function openDiagnostics(privateConversation: boolean): Promise<void> {
  const started = performance.now();
  const status = await instanceStatus().catch(() => null);
  const restMs = status === null ? null : performance.now() - started;
  const gatewayMs = await gatewayLatency().catch(() => null);
  const state = get(app);
  const voice = state.voice;
  const transport = !voice.connected ? null : voice.transport === "relay" ? "Relais WebSocket" : voice.mode === "p2p" ? "Pair-à-pair" : "SFU";
  const input: DiagnosticsInput = {
    clientVersion: CLIENT_VERSION,
    serverVersion: status?.version ?? null,
    serverUptimeSecs: status?.uptime_secs ?? null,
    userAgent: navigator.userAgent,
    desktop: DESKTOP,
    system: SYSTEM_LABELS[SYSTEM],
    voiceTransport: transport,
    voiceMode: voice.connected ? (voice.muted ? "micro coupé" : "micro actif") : null,
    microphone: await microphoneState(),
    speakers: voice.deafened ? "casque coupé" : "active",
    csp: cspState(),
    online: navigator.onLine,
    gatewayStatus: state.gatewayStatus,
    language: navigator.language,
    screen: `${window.screen.width}×${window.screen.height} à ${window.devicePixelRatio}x`,
    restMs,
    gatewayMs,
    voiceMs: voice.connected ? (voice.quality?.rttMs ?? null) : null,
  };
  nativeDialog.set({ kind: "diagnostics", fields: diagnosticsFields(input), report: diagnosticsReport(input), private: privateConversation });
}

function safeModeOn(): boolean {
  try {
    return localStorage.getItem(SAFE_MODE_KEY) === "1";
  } catch {
    return false;
  }
}

async function pluginCommand(context: NativeContext, name: string, args: string): Promise<NativeOutcome> {
  if (secretHere(context)) {
    return { kind: "error", message: `/${name} est une commande de plugin : elle est coupée dans une conversation chiffrée de bout en bout. Rien n'a été envoyé.` };
  }
  if (safeModeOn()) {
    return { kind: "error", message: `Mode sans échec : les plugins sont arrêtés, /${name} n'a rien fait et rien n'a été envoyé.` };
  }
  try {
    const plugins = await import("./plugins/runtime");
    plugins.bootPlugins();
    const outcome = plugins.invokeCommand(name, args, context.channelId ?? context.dmId ?? "");
    return outcome.ok ? { kind: "handled" } : { kind: "error", message: outcome.message };
  } catch {
    return { kind: "error", message: "Plugins indisponibles hors ligne : rien n'a été envoyé." };
  }
}

export async function runNative(context: NativeContext, content: string): Promise<NativeOutcome> {
  const local = commandOf(content);
  if (local !== null) {
    return pluginCommand(context, local.name, local.args);
  }
  const parsed = parseNative(content);
  if (parsed === null) {
    return { kind: "none" };
  }
  if (secretHere(context) && !allowedInSecret(parsed.name)) {
    return { kind: "error", message: `/${parsed.name} enverrait au serveur, en clair, un texte tapé dans une conversation chiffrée de bout en bout : rien n'a été envoyé.` };
  }
  switch (parsed.name) {
    case "status":
      return statusCommand(parsed.args);
    case "note":
      return noteCommand(context, parsed.args);
    case "password":
      return passwordCommand(parsed.args);
    case "diagnostics":
      await openDiagnostics(context.dmId !== null);
      return { kind: "handled" };
    default: {
      const text = chatText(parsed.name, parsed.args, (content) => parseMessage(content, PLAIN_CONTEXT));
      return text.ok ? { kind: "send", content: text.content } : { kind: "error", message: text.error };
    }
  }
}
