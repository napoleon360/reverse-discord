import { get, writable } from "svelte/store";
import { ApiError, idSegment, listDmMessages, listMessages, request, updateStatus } from "./api";
import type { DmMessage, Id, Message, PollDraft } from "./api";
import { composerInsert } from "./chatOverlay";
import {
  ASK_MAX_CHARS,
  CLIENT_VERSION,
  NOTE_MAX_CHARS,
  ORACLE_ANSWERS,
  PICK_MAX_CHOICES,
  RCORD_EPOCH_MS,
  TIMER_MAX_ACTIVE,
  afkNoticeDraft,
  allowedInSecret,
  appendCapped,
  channelStatsDraft,
  chatText,
  clipChars,
  coinFlips,
  diagnosticsFields,
  diagnosticsReport,
  draft,
  durationLabel,
  failureCard,
  formulaLabel,
  guildStatsDraft,
  helpDraft,
  isAiCommand,
  isNamespaced,
  latencyLabel,
  makePassword,
  parseAfk,
  parseChoices,
  parseEchoCommand,
  parsePassword,
  parsePoll,
  parsePomodoro,
  parseRecapScope,
  parseStatus,
  parseTeam,
  parseTimer,
  plainEcho,
  randomIndex,
  rollFormula,
  securityLevel,
  snowflakeDate,
  splitTeams,
  statsDraft,
  timerClock,
  timerVerb,
} from "./companion";
import type { ChannelStatsInput, DiagnosticsInput, EchoButton, EchoDraft, EchoField, EchoMessage, GuildStatsInput } from "./companion";
import { uiIntent } from "./contextMenu";
import { displayNow } from "./displayPrefs";
import { echoEpoch, echoFeed, echoKey, echoTimers, timersStorageKey } from "./echoFeed";
import type { EchoTimer } from "./echoFeed";
import {
  calculate,
  convertMoney,
  convertUnits,
  convertZone,
  currencyCode,
  formatNumber,
  looksLikeClock,
  parseRate,
  parseWhen,
  precisionNote,
  rateKey,
  whenLabel,
  worldClock,
} from "./echoMath";
import type { UserRates } from "./echoMath";
import { recapLines, summarize } from "./echoRecap";
import type { RecapMessage } from "./echoRecap";
import {
  advancePomodoro,
  dueTimers,
  extendTimer,
  findTimer,
  isPaused,
  nextDueIn,
  pauseTimer,
  remainingMs,
  restoreTimers as readStoredTimers,
  resumeTimer,
  serializeTimers,
  startPomodoro,
} from "./echoTimerModel";
import { displayName, localeTag } from "./format";
import { showSystemNotification } from "./notify";
import type { ReminderTarget } from "./panels";
import { ADMINISTRATOR, MANAGE_CHANNELS, MANAGE_GUILD, MANAGE_MESSAGES, MANAGE_WEBHOOKS, MENTION_EVERYONE } from "./permissions";
import { DESKTOP } from "./platform";
import type { CustomStatus } from "./richPresence";
import { commandLists } from "./slashCommands";
import { app, findUser, gatewayLatency, playFx, revealDmMessage, revealMessage, richOf, setPresenceStatus } from "./store";
import { askCompanion, companionStatus, fetchStats, requestRecap, setAfk } from "./systemApi";
import type { CompanionStatus } from "./systemApi";
import { formatTimestamp, timestampToken } from "./timestamps";
import type { TimestampStyle } from "./timestamps";

export type EchoContext = { key: string; guildId: Id | null; channelId: Id | null; dmId: Id | null };

type Scope = EchoContext & { epoch: number };

export type EchoOutcome =
  | { kind: "none" }
  | { kind: "handled" }
  | { kind: "send"; content: string }
  | { kind: "poll"; draft: PollDraft }
  | { kind: "error"; message: string };

export type AfkNotice = {
  guild_id?: Id;
  channel_id?: Id;
  dm_id?: Id;
  message_id: Id;
  users: { user_id: Id; reason: string; since: number; until?: number }[];
};

export type AfkReturn = {
  reason: string;
  since: number;
  returned_at: number;
  mentions: number;
  missed: number;
  guild_id?: Id;
  channel_id?: Id;
  dm_id?: Id;
};

type AfkMention = { message_id: Id; guild_id?: Id; channel_id?: Id; dm_id?: Id; author_id: Id; created_at: number; excerpt: string };

type AfkRecapAnswer = { absence?: { reason: string; since: number; until?: number }; mentions: AfkMention[] };

const STATUS_TTL_MS = 60_000;
const MANAGES = MANAGE_GUILD | MANAGE_CHANNELS | MANAGE_MESSAGES | MANAGE_WEBHOOKS;
const RATES_KEY = "rcord.echo.rates";
const PAUSED_STATUS_SECS = 3_600;
const RECAP_UNREAD_MAX = 100;
const STYLES: readonly TimestampStyle[] = ["t", "T", "d", "D", "f", "F", "R"];

let sequence = 0;
let cachedStatus: { value: CompanionStatus; at: number } | null = null;
let cspViolations = 0;
let ticker: ReturnType<typeof setTimeout> | null = null;
let timerOwner: { userId: Id; epoch: number } | null = null;
let adopting = false;
const cancelled = new Set<string>();

export const askEnabled = writable(false);

function localZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone;
}

function readerLocale(): string {
  return localeTag(displayNow().locale);
}

function secureRandom(): number {
  const buffer = new Uint32Array(1);
  crypto.getRandomValues(buffer);
  return buffer[0] / 4_294_967_296;
}

function nextId(prefix: string): string {
  sequence += 1;
  return `${prefix}-${Date.now()}-${sequence}`;
}

if (typeof document !== "undefined") {
  document.addEventListener("securitypolicyviolation", () => {
    cspViolations += 1;
  });
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") {
      checkTimers();
    }
  });
  window.addEventListener("focus", () => checkTimers());
  window.addEventListener("storage", (event) => {
    if (timerOwner !== null && event.key === timersStorageKey(timerOwner.userId)) {
      adoptStored(event.newValue);
    }
  });
}

export function pushEcho(key: string, entry: EchoDraft): EchoMessage {
  const message: EchoMessage = { ...entry, id: nextId("echo"), createdAt: Date.now() };
  echoFeed.update((feed) => ({ ...feed, [key]: appendCapped(feed[key] ?? [], message) }));
  return message;
}

function pushIn(scope: Scope, entry: EchoDraft): EchoMessage | null {
  return scope.epoch === echoEpoch() ? pushEcho(scope.key, entry) : null;
}

export function dismissEcho(key: string, id: string): void {
  echoFeed.update((feed) => {
    const kept = (feed[key] ?? []).filter((message) => message.id !== id);
    const next = { ...feed };
    if (kept.length === 0) {
      delete next[key];
    } else {
      next[key] = kept;
    }
    return next;
  });
}

export function replaceEcho(key: string, id: string, entry: EchoDraft): void {
  echoFeed.update((feed) => ({
    ...feed,
    [key]: (feed[key] ?? []).map((message) => (message.id === id ? { ...message, ...entry } : message)),
  }));
}

function replaceIn(scope: Scope, id: string, entry: EchoDraft): void {
  if (scope.epoch === echoEpoch()) {
    replaceEcho(scope.key, id, entry);
  }
}

export function clearEcho(key: string): void {
  echoFeed.update((feed) => {
    const next = { ...feed };
    delete next[key];
    return next;
  });
}

export async function serverStatus(force = false): Promise<CompanionStatus | null> {
  if (!force && cachedStatus !== null && Date.now() - cachedStatus.at < STATUS_TTL_MS) {
    return cachedStatus.value;
  }
  try {
    const value = await companionStatus();
    cachedStatus = { value, at: Date.now() };
    askEnabled.set(value.ask_enabled);
    return value;
  } catch {
    return cachedStatus?.value ?? null;
  }
}

function aiSwitchedOff(): void {
  if (cachedStatus !== null) {
    cachedStatus = { value: { ...cachedStatus.value, ask_enabled: false }, at: Date.now() };
  }
  askEnabled.set(false);
}

export function runAction(kind: string): void {
  if (kind === "open-privacy" || kind === "open-blocked") {
    uiIntent.set({ kind: "account", section: "privacy" });
  } else if (kind === "open-sessions") {
    uiIntent.set({ kind: "account", section: "devices" });
  } else if (kind === "open-voice") {
    uiIntent.set({ kind: "account", section: "voice" });
  } else if (kind === "open-appearance") {
    uiIntent.set({ kind: "account", section: "appearance" });
  } else if (kind === "open-keybinds") {
    uiIntent.set({ kind: "account", section: "keybinds" });
  }
}

function copyButton(text: string, label = "Copier"): EchoButton {
  return { kind: "copy", label, payload: text };
}

function shareButton(text: string): EchoButton {
  return { kind: "share", label: "Envoyer dans la conversation", payload: text, primary: true };
}

function rerunButton(command: string, label = "Relancer"): EchoButton {
  return { kind: "rerun", label, payload: command };
}

function timerButtons(timer: EchoTimer): EchoButton[] {
  return [
    isPaused(timer)
      ? { kind: "timer-resume", label: "Reprendre", payload: timer.id, primary: true }
      : { kind: "timer-pause", label: "Pause", payload: timer.id },
    { kind: "timer-extend", label: "+5 min", payload: `${timer.id}|300000` },
    { kind: "timer-stop", label: "Arrêter", payload: timer.id },
  ];
}

function storedOwner(): Id | null {
  return get(app).user?.id ?? null;
}

function ensureOwner(): boolean {
  const userId = storedOwner();
  if (userId === null) {
    return false;
  }
  if (timerOwner === null || timerOwner.userId !== userId || timerOwner.epoch !== echoEpoch()) {
    timerOwner = { userId, epoch: echoEpoch() };
  }
  return true;
}

function persistTimers(list: readonly EchoTimer[]): void {
  if (adopting || timerOwner === null) {
    return;
  }
  if (timerOwner.epoch !== echoEpoch()) {
    timerOwner = null;
    return;
  }
  try {
    const key = timersStorageKey(timerOwner.userId);
    if (list.length === 0) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, serializeTimers(list));
    }
  } catch {
    return;
  }
}

function scheduleTimers(list: readonly EchoTimer[]): void {
  if (ticker !== null) {
    clearTimeout(ticker);
    ticker = null;
  }
  const wait = nextDueIn(list, Date.now());
  if (wait !== null) {
    ticker = setTimeout(checkTimers, Math.min(wait + 25, 30_000));
  }
}

echoTimers.subscribe((list) => {
  persistTimers(list);
  scheduleTimers(list);
});

function storedIds(): Set<string> | null {
  if (timerOwner === null) {
    return null;
  }
  try {
    const stored = readStoredTimers(localStorage.getItem(timersStorageKey(timerOwner.userId)), 0, 50);
    return new Set([...stored.running, ...stored.overdue].map((timer) => timer.id));
  } catch {
    return null;
  }
}

function adoptStored(raw: string | null): void {
  const { running } = readStoredTimers(raw, Date.now(), TIMER_MAX_ACTIVE);
  adopting = true;
  echoTimers.set(running);
  adopting = false;
  scheduleTimers(running);
}

function checkTimers(): void {
  const now = Date.now();
  for (const timer of dueTimers(get(echoTimers), now)) {
    ringTimer(timer.id, now);
  }
}

function focusStatus(timer: EchoTimer): CustomStatus {
  const until = new Date(timer.endsAt).toLocaleTimeString(readerLocale(), { hour: "2-digit", minute: "2-digit" });
  return timer.phase === "focus"
    ? { text: `🍅 Concentration jusqu'à ${until}`, emoji: null, expires_at: Math.ceil(timer.endsAt / 1000) }
    : { text: `☕ Pause jusqu'à ${until}`, emoji: null, expires_at: Math.ceil(timer.endsAt / 1000) };
}

async function applyCustomStatus(status: CustomStatus | null): Promise<string | null> {
  try {
    await updateStatus({ custom_status: status });
    return null;
  } catch (failure) {
    return failure instanceof ApiError && failure.status === 429
      ? "Trop de changements de statut : réessayez dans une minute."
      : failure instanceof Error && failure.message !== ""
        ? failure.message
        : "Le serveur a refusé ce statut.";
  }
}

function pomodoroOwnsStatus(): boolean {
  const userId = storedOwner();
  if (userId === null) {
    return false;
  }
  const current = richOf(get(app), userId).customStatus;
  return current === null || current.text === null || current.text === "" || /^(🍅 Concentration|☕ Pause|⏸ Pomodoro)/u.test(current.text);
}

async function pomodoroStatus(status: CustomStatus | null): Promise<void> {
  if (pomodoroOwnsStatus()) {
    await applyCustomStatus(status);
  }
}

function restoredStatus(previous: CustomStatus | null): CustomStatus | null {
  if (previous === null || previous.text === null || previous.text === "") {
    return null;
  }
  return previous.expires_at !== null && previous.expires_at * 1000 <= Date.now() ? null : previous;
}

function ringTimer(id: string, now: number): void {
  const timer = get(echoTimers).find((entry) => entry.id === id);
  if (timer === undefined) {
    return;
  }
  const stored = storedIds();
  if (stored !== null && !stored.has(id)) {
    echoTimers.update((list) => list.filter((entry) => entry.id !== id));
    return;
  }
  const next = advancePomodoro(timer, now);
  echoTimers.update((list) => (next === null ? list.filter((entry) => entry.id !== id) : list.map((entry) => (entry.id === id ? next : entry))));
  playFx("timer");
  if (timer.kind === "pomodoro") {
    void pomodoroStatus(next === null ? restoredStatus(timer.previousStatus) : focusStatus(next));
    const title = next === null ? "Pomodoro terminé" : next.phase === "focus" ? "Au travail !" : "C'est la pause";
    const body = next === null ? `${timer.rounds} cycle${timer.rounds > 1 ? "s" : ""} terminé${timer.rounds > 1 ? "s" : ""}, bravo.` : `${next.label} pendant ${durationLabel(next.totalMs / 1000)}.`;
    showSystemNotification({ title, body, tag: `rcord-pomodoro-${id}` });
    pushEcho(timer.key, draft(next === null ? "success" : "info", title, body, {
      command: "pomodoro",
      until: next === null ? null : next.endsAt,
      buttons: next === null ? [rerunButton("/pomodoro", "Recommencer")] : [{ kind: "timer-stop", label: "Arrêter le pomodoro", payload: next.id }],
    }));
    return;
  }
  showSystemNotification({ title: "Minuteur terminé", body: timer.label, tag: `rcord-timer-${id}` });
  pushEcho(timer.key, draft("success", "Minuteur terminé", `**${plainEcho(timer.label)}** est arrivé à échéance.`, {
    command: "timer",
    buttons: [rerunButton(`/timer ${Math.max(5, Math.round(timer.totalMs / 1000))}s ${timer.label}`, "Relancer le même")],
  }));
}

export function restoreTimers(): void {
  const userId = storedOwner();
  if (userId === null || !ensureOwner()) {
    return;
  }
  let raw: string | null = null;
  try {
    raw = localStorage.getItem(timersStorageKey(userId));
  } catch {
    return;
  }
  const now = Date.now();
  const { running, overdue } = readStoredTimers(raw, now, TIMER_MAX_ACTIVE);
  echoTimers.set(running);
  for (const timer of overdue) {
    const at = new Date(timer.endsAt).toLocaleTimeString(readerLocale(), { hour: "2-digit", minute: "2-digit" });
    if (timer.kind === "pomodoro") {
      void pomodoroStatus(restoredStatus(timer.previousStatus));
      pushEcho(timer.key, draft("info", "Pomodoro interrompu", `Le cycle **${plainEcho(timer.label)}** devait changer de phase à ${at}, pendant que rcord était fermé : il s'arrête là et votre statut est rétabli.`, { command: "pomodoro", buttons: [rerunButton("/pomodoro", "Recommencer")] }));
    } else {
      pushEcho(timer.key, draft("info", "Minuteur terminé pendant votre absence", `**${plainEcho(timer.label)}** a sonné à ${at}, alors que rcord était fermé.`, { command: "timer" }));
    }
  }
}

function addTimer(timer: EchoTimer): boolean {
  if (!ensureOwner() || get(echoTimers).length >= TIMER_MAX_ACTIVE) {
    return false;
  }
  echoTimers.update((list) => [...list, timer]);
  return true;
}

export function startTimer(key: string, secs: number, label: string): EchoDraft {
  if (get(echoTimers).length >= TIMER_MAX_ACTIVE) {
    return draft("warning", "Trop de minuteurs", `${TIMER_MAX_ACTIVE} minuteurs au plus en même temps : arrêtez-en un avant d'en lancer un autre.`, { command: "timer" });
  }
  const now = Date.now();
  const timer: EchoTimer = {
    id: nextId("timer"),
    label,
    key,
    endsAt: now + secs * 1000,
    pausedLeft: null,
    totalMs: secs * 1000,
    kind: "timer",
    phase: null,
    round: 1,
    rounds: 1,
    focusMs: 0,
    breakMs: 0,
    longMs: 0,
    previousStatus: null,
  };
  if (!addTimer(timer)) {
    return draft("warning", "Minuteur non lancé", "Connectez-vous pour lancer un minuteur.", { command: "timer" });
  }
  return draft("success", "Minuteur lancé", `**${plainEcho(label)}** sonnera dans ${durationLabel(secs)}.`, {
    command: "timer",
    until: timer.endsAt,
    footer: "Minuteur gardé sur cet appareil : il survit à un rechargement et sonne une seule fois même avec plusieurs onglets.",
    buttons: timerButtons(timer),
  });
}

export function cancelTimer(id: string): void {
  const timer = get(echoTimers).find((entry) => entry.id === id);
  echoTimers.update((list) => list.filter((entry) => entry.id !== id));
  if (timer?.kind === "pomodoro") {
    void pomodoroStatus(restoredStatus(timer.previousStatus));
  }
}

function changeTimer(id: string, change: (timer: EchoTimer, now: number) => EchoTimer): void {
  const now = Date.now();
  const current = get(echoTimers).find((timer) => timer.id === id);
  if (current === undefined) {
    return;
  }
  const updated = change(current, now);
  echoTimers.update((list) => list.map((timer) => (timer.id === id ? updated : timer)));
  if (updated.kind !== "pomodoro" || updated === current) {
    return;
  }
  void pomodoroStatus(
    isPaused(updated)
      ? { text: "⏸ Pomodoro en pause", emoji: null, expires_at: Math.ceil(now / 1000) + PAUSED_STATUS_SECS }
      : focusStatus(updated),
  );
}

export function pauseEchoTimer(id: string): void {
  changeTimer(id, pauseTimer);
}

export function resumeEchoTimer(id: string): void {
  changeTimer(id, resumeTimer);
}

export function extendEchoTimer(id: string, ms: number): void {
  changeTimer(id, (timer, now) => extendTimer(timer, ms, now));
}

function timerList(): EchoDraft {
  const listed = get(echoTimers);
  const now = Date.now();
  if (listed.length === 0) {
    return draft("info", "Aucun minuteur", "Lancez-en un avec /timer 5m Pâtes ou /pomodoro.", { command: "timer" });
  }
  return draft("info", "Vos minuteurs", `${listed.length} minuteur${listed.length > 1 ? "s" : ""} actif${listed.length > 1 ? "s" : ""} sur cet appareil.`, {
    command: "timer",
    fields: listed.map((timer, index) => ({
      label: `${index + 1}. ${timer.label}`,
      value: `${timerClock(remainingMs(timer, now))}${isPaused(timer) ? " (en pause)" : ""}`,
    })),
    footer: "Désignez un minuteur par son numéro ou son nom : /timer pause 2, /timer stop Pâtes.",
  });
}

function timerCommand(scope: Scope, args: string): EchoDraft {
  const order = timerVerb(args);
  if (order.verb === "list") {
    return timerList();
  }
  if (order.verb === "start") {
    const parsed = parseTimer(order.target);
    return parsed.ok ? startTimer(scope.key, parsed.secs, parsed.label) : draft("warning", "Minuteur non lancé", parsed.error, { command: "timer" });
  }
  const found = findTimer(get(echoTimers), order.target);
  if (found.kind === "none") {
    return draft("warning", "Minuteur introuvable", order.target === "" ? "Aucun minuteur n'est en cours." : `Aucun minuteur ne correspond à « ${plainEcho(order.target)} ».`, { command: "timer" });
  }
  if (found.kind === "ambiguous") {
    return draft("warning", "Lequel ?", `Plusieurs minuteurs correspondent : ${found.matches.map((timer) => plainEcho(timer.label)).join(", ")}. Précisez son nom ou son numéro (/timer list).`, { command: "timer" });
  }
  const timer = found.timer;
  if (order.verb === "pause") {
    pauseEchoTimer(timer.id);
    return draft("info", "Minuteur en pause", `**${plainEcho(timer.label)}** est en pause.`, { command: "timer", buttons: timerButtons(pauseTimer(timer, Date.now())) });
  }
  if (order.verb === "resume") {
    resumeEchoTimer(timer.id);
    const resumed = resumeTimer(timer, Date.now());
    return draft("success", "Minuteur relancé", `**${plainEcho(timer.label)}** repart.`, { command: "timer", until: resumed.endsAt, buttons: timerButtons(resumed) });
  }
  if (order.verb === "extend") {
    if (order.secs <= 0) {
      return draft("warning", "Durée illisible", "Exemple : /timer +10m ou /timer add 5m Pâtes.", { command: "timer" });
    }
    extendEchoTimer(timer.id, order.secs * 1000);
    const longer = extendTimer(timer, order.secs * 1000, Date.now());
    return draft("success", "Minuteur prolongé", `**${plainEcho(timer.label)}** prend ${durationLabel(order.secs)} de plus.`, { command: "timer", until: isPaused(longer) ? null : longer.endsAt, buttons: timerButtons(longer) });
  }
  cancelTimer(timer.id);
  return draft("info", "Minuteur arrêté", `**${plainEcho(timer.label)}** est arrêté.`, { command: "timer" });
}

function pomodoroCommand(scope: Scope, args: string): EchoDraft {
  const parsed = parsePomodoro(args);
  if (!parsed.ok) {
    return draft("warning", "Pomodoro non lancé", parsed.error, { command: "pomodoro" });
  }
  const running = get(echoTimers).find((timer) => timer.kind === "pomodoro");
  if ("stop" in parsed) {
    if (running === undefined) {
      return draft("info", "Aucun pomodoro", "Aucun cycle n'est en cours.", { command: "pomodoro" });
    }
    cancelTimer(running.id);
    return draft("info", "Pomodoro arrêté", "Le cycle est arrêté et votre statut est rétabli.", { command: "pomodoro" });
  }
  if (running !== undefined) {
    return draft("warning", "Pomodoro déjà en cours", `${running.label} : arrêtez-le d'abord avec /pomodoro stop.`, { command: "pomodoro", buttons: timerButtons(running) });
  }
  if (get(echoTimers).length >= TIMER_MAX_ACTIVE) {
    return draft("warning", "Trop de minuteurs", `${TIMER_MAX_ACTIVE} minuteurs au plus en même temps.`, { command: "pomodoro" });
  }
  const userId = storedOwner();
  const previous = userId === null ? null : richOf(get(app), userId).customStatus;
  const timer = startPomodoro({
    id: nextId("pomodoro"),
    key: scope.key,
    now: Date.now(),
    focusMs: parsed.plan.focusSecs * 1000,
    breakMs: parsed.plan.breakSecs * 1000,
    longMs: parsed.plan.longSecs * 1000,
    rounds: parsed.plan.rounds,
    previousStatus: previous,
  });
  if (!addTimer(timer)) {
    return draft("warning", "Pomodoro non lancé", "Connectez-vous pour lancer un pomodoro.", { command: "pomodoro" });
  }
  void applyCustomStatus(focusStatus(timer));
  return draft("success", "Pomodoro lancé", `${parsed.plan.rounds} cycle${parsed.plan.rounds > 1 ? "s" : ""} de ${durationLabel(parsed.plan.focusSecs)} de travail et ${durationLabel(parsed.plan.breakSecs)} de pause, grande pause de ${durationLabel(parsed.plan.longSecs)} à la fin.`, {
    command: "pomodoro",
    until: timer.endsAt,
    footer: "Votre statut affiche « Concentration » et expire de lui-même côté serveur, même si vous fermez rcord.",
    buttons: timerButtons(timer),
  });
}

function calcDraft(args: string): EchoDraft {
  const result = calculate(args);
  if (!result.ok) {
    return draft("warning", "Calcul impossible", result.error, { command: "calc" });
  }
  const shown = args.trim().replace(/`/g, "");
  const value = formatNumber(result.value, readerLocale());
  return draft("success", "Calcul", `\`${shown}\` = **${value}**`, {
    command: "calc",
    footer: precisionNote(result.value) ?? "Calcul local, sans évaluation de code.",
    buttons: [copyButton(String(result.value)), shareButton(`${shown} = ${value}`)],
  });
}

function ratesKey(): string {
  return `${RATES_KEY}:${get(app).user?.id ?? "anonyme"}`;
}

function readRates(): UserRates {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(ratesKey()) ?? "{}");
    if (typeof parsed !== "object" || parsed === null) {
      return {};
    }
    const rates: Record<string, { rate: number; at: number }> = {};
    for (const [key, value] of Object.entries(parsed as Record<string, unknown>)) {
      const entry = value as { rate?: unknown; at?: unknown };
      if (/^[A-Z]{3}>[A-Z]{3}$/.test(key) && typeof entry.rate === "number" && entry.rate > 0 && typeof entry.at === "number") {
        rates[key] = { rate: entry.rate, at: entry.at };
      }
    }
    return rates;
  } catch {
    return {};
  }
}

function writeRates(rates: UserRates): boolean {
  try {
    if (Object.keys(rates).length === 0) {
      localStorage.removeItem(ratesKey());
    } else {
      localStorage.setItem(ratesKey(), JSON.stringify(rates));
    }
    return true;
  } catch {
    return false;
  }
}

function rateDraft(args: string): EchoDraft {
  const words = args.trim().toLowerCase();
  const rates = readRates();
  const locale = readerLocale();
  if (words === "" || words === "list" || words === "liste") {
    const entries = Object.entries(rates);
    return draft("info", "Vos taux de change", entries.length === 0 ? "Aucun taux enregistré sur cet appareil. Exemple : /rate EUR USD 1,08." : `${entries.length} taux enregistré${entries.length > 1 ? "s" : ""} sur cet appareil.`, {
      command: "rate",
      fields: entries.map(([key, entry]) => ({ label: key.replace(">", " → "), value: `${formatNumber(entry.rate, locale)} (le ${new Date(entry.at).toLocaleDateString(locale)})` })),
      footer: "Les taux irrévocables des anciennes monnaies de l'euro et les ancrages officiels (francs CFA, CFP, comorien, dobra) sont intégrés et n'ont pas besoin de taux.",
    });
  }
  if (words === "clear" || words === "effacer" || words === "reset") {
    writeRates({});
    return draft("info", "Taux effacés", "Tous vos taux de change enregistrés ont été retirés de cet appareil.", { command: "rate" });
  }
  const parsed = parseRate(args);
  if (!parsed.ok) {
    return draft("warning", "Taux non enregistré", parsed.error, { command: "rate" });
  }
  const key = rateKey(parsed.from, parsed.to);
  if (parsed.rate === null) {
    const known = rates[key];
    return draft("info", `Taux ${parsed.from} → ${parsed.to}`, known === undefined ? "Aucun taux enregistré pour cette paire." : `1 ${parsed.from} = **${formatNumber(known.rate, locale)} ${parsed.to}** (saisi le ${new Date(known.at).toLocaleDateString(locale)}).`, { command: "rate" });
  }
  const next: Record<string, { rate: number; at: number }> = { ...rates, [key]: { rate: parsed.rate, at: Date.now() } };
  delete next[rateKey(parsed.to, parsed.from)];
  if (!writeRates(next)) {
    return draft("warning", "Taux non enregistré", "Le stockage local de ce navigateur est indisponible.", { command: "rate" });
  }
  return draft("success", "Taux enregistré", `1 ${parsed.from} = **${formatNumber(parsed.rate, locale)} ${parsed.to}**, sur cet appareil uniquement.`, {
    command: "rate",
    buttons: [rerunButton(`/convert 100 ${parsed.from} ${parsed.to}`, `Convertir 100 ${parsed.from}`)],
  });
}

function convertArguments(args: string): string[] {
  const text = args.trim().replace(/\s+(?:en|vers|→|->)\s+/gi, " ");
  const words = text.split(/\s+/).filter((word) => word !== "");
  const glued = /^([+-]?\d[\d.,]*(?:e[+-]?\d+)?)([a-z°µ€$£][\w/°²³µ]*)$/i.exec(words[0] ?? "");
  return glued !== null && words.length === 2 ? [glued[1], glued[2], words[1]] : words;
}

function convertDraft(args: string): EchoDraft {
  const words = convertArguments(args);
  if (words.length !== 3) {
    return draft("warning", "Conversion impossible", "Usage : /convert <valeur> <source> <cible>, par exemple /convert 12 km mi, /convert 20 c f, /convert 100 eur xof ou /convert 18:30 Paris Tokyo.", { command: "convert" });
  }
  const [value, from, to] = words;
  const locale = readerLocale();
  if (looksLikeClock(value)) {
    const zone = convertZone(value, from, to, Date.now(), locale, localZone());
    if (!zone.ok) {
      return draft("warning", "Conversion impossible", zone.error, { command: "convert" });
    }
    const full = timestampToken(zone.seconds, "F");
    const relative = timestampToken(zone.seconds, "R");
    return draft("success", "Fuseaux horaires", `${zone.source} (${zone.fromZone}) correspond à **${zone.shown}** (${zone.toZone}).`, {
      command: "convert",
      fields: [
        { label: "Date complète", value: full },
        { label: "Relatif", value: relative },
      ],
      report: `${full} ${relative}`,
      action: { kind: "copy-report", label: "Copier les horodatages" },
      footer: "Collés dans un message, ils s'affichent dans le fuseau et la langue de chaque lecteur.",
      buttons: [shareButton(full)],
    });
  }
  if (currencyCode(from) !== null && currencyCode(to) !== null) {
    const money = convertMoney(value, from, to, readRates());
    if (!money.ok) {
      return draft("warning", "Conversion impossible", money.error, { command: "convert", buttons: [rerunButton(`/rate ${currencyCode(from)} ${currencyCode(to)}`, "Voir le taux enregistré")] });
    }
    const line = `${formatNumber(money.value, locale)} ${money.from} = ${formatNumber(Math.round(money.result * 100) / 100, locale)} ${money.to}`;
    return draft("success", "Conversion de devises", `${formatNumber(money.value, locale)} ${money.from} = **${formatNumber(Math.round(money.result * 100) / 100, locale)} ${money.to}**`, {
      command: "convert",
      fields: [{ label: "Taux", value: `1 ${money.from} = ${formatNumber(money.rate, locale)} ${money.to}` }],
      footer: money.fixed
        ? money.peg
          ? "Parité fixe officielle avec l'euro (ancrage), valable hors ligne."
          : "Taux de conversion irrévocable de l'euro, valable hors ligne."
        : `Taux saisi par vous le ${new Date(money.ratedAt ?? Date.now()).toLocaleDateString(locale)} : vérifiez qu'il est à jour.`,
      buttons: [copyButton(line), shareButton(line)],
    });
  }
  const unit = convertUnits(value, from, to);
  if (!unit.ok) {
    return draft("warning", "Conversion impossible", unit.error, { command: "convert" });
  }
  const line = `${formatNumber(unit.value, locale)} ${unit.from} = ${formatNumber(unit.result, locale)} ${unit.to}`;
  return draft("success", "Conversion", `${formatNumber(unit.value, locale)} ${unit.from} = **${formatNumber(unit.result, locale)} ${unit.to}**`, {
    command: "convert",
    footer: "Conversion locale.",
    buttons: [copyButton(formatNumber(unit.result, "en-US").replace(/,/g, "")), shareButton(line)],
  });
}

function timeDraft(args: string): EchoDraft {
  const words = args.trim().split(/\s+/).filter((word) => word !== "");
  const now = Date.now();
  const locale = readerLocale();
  const zone = localZone();
  let at = Math.floor(now / 1000);
  let consumed = 0;
  if (words.length > 0) {
    const wall = words[0];
    if (looksLikeClock(wall)) {
      const seconds = convertZone(wall, "local", "local", now, locale, zone);
      if (seconds.ok) {
        at = seconds.seconds;
        consumed = 1;
      }
    } else {
      const when = parseWhen(words.join(" "), now, zone);
      if (when.ok) {
        at = when.at;
        consumed = when.used;
      }
    }
  }
  const zones = words.slice(consumed);
  const clock = worldClock(zones.length === 0 ? ["local", "UTC"] : ["local", ...zones], at * 1000, locale, zone);
  const tokens: EchoField[] = STYLES.map((style) => ({ label: `<t:…:${style}>`, value: timestampToken(at, style), group: "Horodatages à coller" }));
  const unknown = clock.unknown.length === 0 ? "" : ` Fuseau inconnu : ${clock.unknown.join(", ")}.`;
  return draft("info", consumed === 0 ? "Horloge mondiale" : `Le ${whenLabel(at, now, locale, zone)}`, `Heures correspondantes dans chaque fuseau.${unknown}`, {
    command: "time",
    fields: [
      ...clock.lines.map((line) => ({ label: `${line.zone} (${line.offset})`, value: `${line.time}, ${line.date}${line.note === null ? "" : ` · ${line.note}`}`, group: "Fuseaux" })),
      ...tokens,
    ],
    footer: "Un horodatage collé dans un message s'affiche dans le fuseau et la langue de chaque lecteur.",
    buttons: [copyButton(timestampToken(at, "F"), "Copier <t:…:F>"), copyButton(timestampToken(at, "R"), "Copier <t:…:R>"), shareButton(`${timestampToken(at, "F")} (${timestampToken(at, "R")})`)],
  });
}

async function afkCommand(args: string): Promise<EchoDraft | null> {
  const parsed = parseAfk(args);
  if (!parsed.ok) {
    return draft("warning", "Statut inchangé", parsed.error, { command: "afk" });
  }
  if (parsed.afk.kind === "off") {
    try {
      const current = await request<{ reason: string; since: number } | null>("GET", "/users/@me/afk");
      if (current === null) {
        return draft("info", "Vous n'étiez pas absent", "Aucune absence en cours : rien à terminer.", { command: "afk" });
      }
      await request<void>("DELETE", "/users/@me/afk");
      return null;
    } catch (failure) {
      return draft("warning", "Statut inchangé", failure instanceof Error ? failure.message : "Le serveur a refusé la demande.", { command: "afk" });
    }
  }
  try {
    const body: { reason: string; duration_secs?: number } = { reason: parsed.afk.reason };
    if (parsed.afk.durationSecs !== null) {
      body.duration_secs = parsed.afk.durationSecs;
    }
    const status = await request<{ reason: string; since: number; until?: number }>("PUT", "/users/@me/afk", body);
    const back = status.until === undefined ? null : new Date(status.until * 1000).toLocaleTimeString(readerLocale(), { hour: "2-digit", minute: "2-digit" });
    return draft("success", "Vous êtes absent", `${status.reason === "" ? "Echo préviendra quiconque vous mentionne." : `Echo préviendra quiconque vous mentionne : ${plainEcho(status.reason)}.`}${back === null ? "" : ` Retour estimé vers ${back}.`}`, {
      command: "afk",
      footer: "En ligne, vous passez Absent ; Ne pas déranger et Invisible restent tels quels. Tout s'efface à votre prochain message, avec un résumé des mentions reçues.",
      buttons: [{ kind: "afk-off", label: "Je suis de retour", payload: "" }],
    });
  } catch (failure) {
    return draft("warning", "Statut inchangé", failure instanceof ApiError && failure.status === 429 ? "Trop de changements d'absence : réessayez dans une minute." : failure instanceof Error ? failure.message : "Le serveur a refusé le statut absent.", { command: "afk" });
  }
}

function mentionPlace(mention: AfkMention): string {
  const state = get(app);
  if (mention.dm_id !== undefined) {
    const channel = state.dms.find((entry) => entry.id === mention.dm_id);
    return channel?.name ?? "message privé";
  }
  const channel = state.channelIndex.find((entry) => entry.id === mention.channel_id) ?? state.channels.find((entry) => entry.id === mention.channel_id);
  const guild = state.guilds.find((entry) => entry.id === mention.guild_id);
  return `${channel === undefined ? "#salon" : `#${channel.name}`}${guild === undefined ? "" : ` (${guild.name})`}`;
}

function jumpPayload(guildId: Id | null | undefined, channelId: Id | null | undefined, dmId: Id | null | undefined, messageId: Id): string {
  return dmId !== null && dmId !== undefined ? `dm:${dmId}:${messageId}` : `channel:${guildId ?? ""}:${channelId ?? ""}:${messageId}`;
}

function returnKey(event: AfkReturn): string {
  if (event.dm_id !== undefined) {
    return echoKey("dm", event.dm_id);
  }
  if (event.channel_id !== undefined) {
    return echoKey("channel", event.channel_id);
  }
  const state = get(app);
  if (state.mode === "home" && state.activeDmId !== null) {
    return echoKey("dm", state.activeDmId);
  }
  return state.activeChannelId === null ? "" : echoKey("channel", state.activeChannelId);
}

export async function showAfkReturn(event: AfkReturn): Promise<void> {
  const key = returnKey(event);
  const epoch = echoEpoch();
  if (key === "") {
    return;
  }
  let recap: AfkRecapAnswer = { mentions: [] };
  if (event.mentions > 0) {
    try {
      recap = await request<AfkRecapAnswer>("GET", "/users/@me/afk/mentions");
    } catch {
      recap = { mentions: [] };
    }
  }
  if (epoch !== echoEpoch()) {
    return;
  }
  const state = get(app);
  const away = durationLabel(Math.max(0, event.returned_at - event.since));
  const listed = recap.mentions.slice(0, 10);
  const fields: EchoField[] = listed.map((mention) => ({
    label: `${displayName(findUser(state, mention.author_id), mention.author_id)} · ${mentionPlace(mention)}`,
    value: mention.excerpt === "" ? "(sans texte)" : mention.excerpt,
    group: "Mentions reçues",
  }));
  const buttons: EchoButton[] = listed.slice(0, 4).map((mention, index) => ({
    kind: "jump",
    label: `Aller à la mention ${index + 1}`,
    payload: jumpPayload(mention.guild_id, mention.channel_id, mention.dm_id, mention.message_id),
  }));
  const shown = recap.mentions.length;
  const hidden = Math.max(0, event.mentions - shown);
  const more = Math.max(0, shown - listed.length) + event.missed;
  const total = Math.max(shown, event.mentions) + event.missed;
  pushEcho(key, draft("success", "Bon retour !", `Vous étiez absent depuis ${away}${event.reason === "" ? "" : ` (${plainEcho(event.reason)})`}. ${total === 0 ? "Personne ne vous a mentionné." : `${total} mention${total > 1 ? "s" : ""} reçue${total > 1 ? "s" : ""} pendant votre absence.`}`, {
    command: "afk",
    fields,
    footer: hidden > 0
      ? `${hidden} mention${hidden > 1 ? "s" : ""} sans détail ici : déjà consultée${hidden > 1 ? "s" : ""} sur un autre appareil ou impossible${hidden > 1 ? "s" : ""} à relire pour le moment.`
      : more > 0
        ? `Et ${more} autre${more > 1 ? "s" : ""} : seules les 50 premières sont gardées.`
        : total > 0
          ? "Seules les mentions encore visibles pour vous sont affichées."
          : null,
    buttons,
  }));
  if (recap.mentions.length > 0) {
    try {
      await request<void>("DELETE", "/users/@me/afk/mentions");
    } catch {
      return;
    }
  }
}

async function statsCommand(scope: Scope, args: string): Promise<EchoDraft> {
  const wanted = args.trim().toLowerCase();
  const locale = readerLocale();
  const offset = -new Date().getTimezoneOffset();
  try {
    if (wanted === "salon" || wanted === "channel" || wanted === "ici") {
      if (scope.channelId === null || scope.dmId !== null) {
        return draft("warning", "Pas de salon ici", "/stats salon s'utilise dans un salon de serveur.", { command: "stats" });
      }
      const stats = await request<ChannelStatsInput>("GET", `/channels/${idSegment(scope.channelId)}/echo-stats`);
      const name = get(app).channels.find((channel) => channel.id === scope.channelId)?.name ?? "salon";
      return channelStatsDraft(name, stats, offset, locale);
    }
    if (wanted === "serveur" || wanted === "server" || wanted === "guild") {
      if (scope.guildId === null) {
        return draft("warning", "Pas de serveur ici", "/stats serveur s'utilise dans un salon de serveur.", { command: "stats" });
      }
      const stats = await request<GuildStatsInput>("GET", `/guilds/${idSegment(scope.guildId)}/echo-stats`);
      const name = get(app).guilds.find((guild) => guild.id === scope.guildId)?.name ?? "serveur";
      return guildStatsDraft(name, stats, offset, locale);
    }
    if (wanted !== "" && wanted !== "moi" && wanted !== "me") {
      return draft("warning", "Statistiques", "Usage : /stats, /stats salon ou /stats serveur.", { command: "stats" });
    }
    const personal = statsDraft(await fetchStats());
    return { ...personal, buttons: scope.guildId === null ? [] : [rerunButton("/stats salon", "Ce salon"), rerunButton("/stats serveur", "Ce serveur")] };
  } catch (failure) {
    return draft("warning", "Statistiques indisponibles", failure instanceof ApiError && failure.status === 429
      ? "Trop de demandes : réessayez dans une minute."
      : failure instanceof ApiError && (failure.status === 403 || failure.status === 404)
        ? "Vous ne voyez pas ce salon ou ce serveur."
        : "Le serveur n'a pas pu calculer ces statistiques.", { command: "stats" });
  }
}

function snowflakeMs(id: Id): number {
  return snowflakeDate(id, RCORD_EPOCH_MS)?.getTime() ?? 0;
}

function recapMessage(message: Message | DmMessage, me: Id | null): RecapMessage {
  const state = get(app);
  const author = findUser(state, message.author_id);
  return {
    id: message.id,
    authorId: message.author_id,
    authorName: displayName(author, message.author_id),
    content: message.content,
    at: snowflakeMs(message.id),
    pinned: message.pinned === true,
    reactions: (message.reactions ?? []).reduce((sum, reaction) => sum + reaction.count, 0),
    attachments: (message.attachments ?? []).length,
    poll: message.poll !== undefined,
    mentionsMe: me !== null && (message.mentions ?? []).some((user) => user.id === me),
    bot: author?.bot === true || ("author_bot" in message && message.author_bot === true),
  };
}

async function recapCommand(scope: Scope, args: string): Promise<void> {
  const parsed = parseRecapScope(args);
  if (parsed === null) {
    pushIn(scope, draft("warning", "Récapitulatif", "Usage : /recap, /recap 50, /recap 100, /recap non-lus ou /recap ia.", { command: "recap" }));
    return;
  }
  if (parsed.kind === "ai") {
    await aiRecap(scope, parsed.count);
    return;
  }
  const state = get(app);
  const me = state.user?.id ?? null;
  if (scope.dmId === null && scope.channelId === null) {
    pushIn(scope, draft("warning", "Rien à résumer", "/recap s'utilise dans un salon ou une conversation.", { command: "recap" }));
    return;
  }
  const placeholder = pushIn(scope, draft("info", "Echo lit la conversation…", parsed.kind === "unread" ? "Lecture des messages non lus." : `Lecture des ${parsed.count} derniers messages.`, { command: "recap" }));
  if (placeholder === null) {
    return;
  }
  try {
    const anchor = parsed.kind === "unread" ? unreadAnchor(scope) : { after: null };
    if (anchor === null) {
      replaceIn(scope, placeholder.id, draft("info", "Tout est lu", "Aucun message non lu ici depuis votre arrivée. Essayez /recap 50 pour les derniers messages.", { command: "recap", buttons: [rerunButton("/recap 50", "Résumer les 50 derniers")] }));
      return;
    }
    const after = anchor.after;
    const limit = parsed.kind === "unread" ? RECAP_UNREAD_MAX : parsed.count;
    const cursor = after === null ? {} : { after };
    const listed: (Message | DmMessage)[] = scope.dmId !== null ? await listDmMessages(scope.dmId, cursor, limit) : await listMessages(scope.channelId ?? "", cursor, limit);
    const readable = listed.filter((message) => message.content !== "" || (message.attachments ?? []).length > 0 || message.poll !== undefined);
    const summary = summarize(readable.map((message) => recapMessage(message, me)));
    if (summary.count === 0) {
      replaceIn(scope, placeholder.id, draft("info", "Rien à résumer", "Aucun message lisible ici pour le moment.", { command: "recap" }));
      return;
    }
    const locale = readerLocale();
    const span = summary.from === null || summary.to === null
      ? ""
      : ` entre ${new Date(summary.from).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" })} et ${new Date(summary.to).toLocaleString(locale, { timeStyle: "short" })}`;
    const jumps: EchoButton[] = [...summary.mentions, ...summary.questions, ...summary.pinned].slice(0, 3).map((quote, index) => ({
      kind: "jump",
      label: `Aller au message ${index + 1}`,
      payload: jumpPayload(scope.guildId, scope.channelId, scope.dmId, quote.messageId),
    }));
    const ai = get(askEnabled) && parsed.kind === "latest" && parsed.count <= 50 ? [{ kind: "ai-recap" as const, label: "Résumé par l'IA locale", payload: String(parsed.count) }] : [];
    replaceIn(scope, placeholder.id, draft("info", parsed.kind === "unread" ? "Récapitulatif des non-lus" : "Récapitulatif de la conversation", `${summary.count} message${summary.count > 1 ? "s" : ""}${span}, analysés sur cet appareil.`, {
      command: "recap",
      fields: recapLines(summary),
      footer: parsed.kind === "unread" && listed.length >= limit
        ? `Seuls les ${limit} premiers messages non lus ont été lus.`
        : "Résumé local : aucune IA, rien n'est envoyé hors de votre instance.",
      buttons: [...jumps, ...ai],
    }));
  } catch (failure) {
    replaceIn(scope, placeholder.id, draft("warning", "Pas de récapitulatif", failure instanceof ApiError && failure.status === 403 ? "Vous ne pouvez pas lire l'historique ici." : "Les messages n'ont pas pu être chargés, réessayez.", { command: "recap" }));
  }
}

function unreadAnchor(scope: Scope): { after: Id | null } | null {
  const state = get(app);
  const conversation = scope.dmId ?? scope.channelId;
  if (conversation === null) {
    return null;
  }
  const marker = scope.dmId !== null
    ? (state.activeDmId === scope.dmId ? state.dmUnreadMarkerId : null)
    : (state.activeChannelId === scope.channelId ? state.unreadMarkerId : null);
  if (marker !== null) {
    return { after: marker === "0" ? null : marker };
  }
  const mark = state.readStates[conversation];
  if (mark === undefined || mark.lastMessageId === null || mark.lastReadId === mark.lastMessageId) {
    return null;
  }
  return { after: mark.lastReadId };
}

async function aiRecap(scope: Scope, count: number): Promise<void> {
  if ((await serverStatus())?.ask_enabled !== true) {
    pushIn(scope, draft("info", "IA locale non activée", "L'administration de cette instance n'a pas branché d'IA locale : le récapitulatif local (/recap) reste disponible.", { command: "recap" }));
    return;
  }
  const target = scope.dmId !== null ? { dm_id: scope.dmId } : scope.channelId !== null ? { channel_id: scope.channelId } : null;
  if (target === null) {
    return;
  }
  const thinking = pushIn(scope, draft("info", "Echo résume avec l'IA locale…", `Lecture des ${count} derniers messages.`, { command: "recap" }));
  if (thinking === null) {
    return;
  }
  replaceIn(scope, thinking.id, { ...draft("info", "Echo résume avec l'IA locale…", `Lecture des ${count} derniers messages.`, { command: "recap" }), buttons: [{ kind: "cancel", label: "Annuler", payload: thinking.id }] });
  try {
    const answer = await requestRecap(target, count);
    if (cancelled.delete(thinking.id)) {
      return;
    }
    replaceIn(scope, thinking.id, draft("info", "Résumé de la conversation", answer.summary, {
      command: "recap",
      footer: `Résumé généré localement par ${answer.model} à partir de ${answer.message_count} message${answer.message_count > 1 ? "s" : ""}${answer.truncated ? " (tronqué)" : ""}.`,
      buttons: [copyButton(answer.summary)],
    }));
  } catch (failure) {
    if (cancelled.delete(thinking.id)) {
      return;
    }
    const error = failure instanceof ApiError ? failure : null;
    if (error?.status === 404) {
      aiSwitchedOff();
    }
    const message = error?.status === 404
      ? "L'IA locale n'est pas activée sur cette instance."
      : error?.code === 40069
        ? "Echo ne résume jamais une conversation chiffrée de bout en bout."
        : error?.status === 429
          ? "Limite atteinte : 5 demandes par minute. Réessayez dans un instant."
          : "Le moteur d'IA local de l'instance ne répond pas pour le moment.";
    replaceIn(scope, thinking.id, draft("warning", "Pas de résumé", message, { command: "recap" }));
  }
}

export function showAfkNotice(notice: AfkNotice): void {
  const key = notice.dm_id !== undefined
    ? echoKey("dm", notice.dm_id)
    : notice.channel_id !== undefined
      ? echoKey("channel", notice.channel_id)
      : null;
  if (key === null) {
    return;
  }
  const state = get(app);
  for (const entry of notice.users) {
    pushEcho(key, afkNoticeDraft(displayName(findUser(state, entry.user_id), entry.user_id), entry.reason, entry.since, Date.now(), entry.until ?? null, readerLocale()));
  }
}

function botCommands(guildId: Id | null): { name: string; description: string; origin: string }[] {
  if (guildId === null) {
    return [];
  }
  return (get(commandLists)[guildId] ?? []).map((command) => ({
    name: command.name,
    description: command.description,
    origin: command.application_name,
  }));
}

async function ping(scope: Scope): Promise<void> {
  const placeholder = pushIn(scope, draft("diagnostic", "Mesure en cours…", "Echo interroge l'API, le gateway et la voix.", { command: "ping" }));
  if (placeholder === null) {
    return;
  }
  const started = performance.now();
  const status = await serverStatus(true);
  const rest = status === null ? null : performance.now() - started;
  const gateway = await gatewayLatency().catch(() => null);
  const state = get(app);
  const voice = state.voice.connected ? (state.voice.quality?.rttMs ?? null) : null;
  replaceIn(scope, placeholder.id, draft("diagnostic", "Pong !", "Latences mesurées à l'instant depuis ce client.", {
    command: "ping",
    fields: [
      { label: "API REST", value: latencyLabel(rest) },
      { label: "Gateway WebSocket", value: latencyLabel(gateway) },
      { label: "Voix", value: state.voice.connected ? latencyLabel(voice) : "pas d'appel en cours" },
      { label: "Version du serveur", value: status?.version ?? "inconnue" },
      { label: "Disponibilité", value: status === null ? "inconnue" : durationLabel(status.uptime_secs) },
    ],
    buttons: [rerunButton("/ping", "Mesurer à nouveau")],
  }));
}

function serverInfo(scope: Scope): EchoDraft {
  const state = get(app);
  const guild = scope.guildId === null ? null : (state.guilds.find((entry) => entry.id === scope.guildId) ?? null);
  if (guild === null) {
    return draft("warning", "Pas de serveur ici", "/serverinfo s'utilise dans un salon de serveur.", { command: "serverinfo" });
  }
  const locale = readerLocale();
  const everyone = state.roles.find((role) => role.id === guild.id) ?? null;
  const base = everyone?.permissions ?? 0;
  const created = snowflakeDate(guild.id, RCORD_EPOCH_MS);
  const owner = findUser(state, guild.owner_id);
  return draft("info", guild.name, "Fiche du serveur, établie à partir de ce que vous pouvez voir.", {
    command: "serverinfo",
    fields: [
      { label: "Créé le", value: created === null ? "inconnu" : created.toLocaleDateString(locale, { dateStyle: "long" }) },
      { label: "Propriétaire", value: displayName(owner, guild.owner_id) },
      { label: "Membres", value: String(state.members.length) },
      { label: "Salons visibles", value: String(state.channels.filter((channel) => channel.kind !== "category").length) },
      { label: "Rôles", value: String(state.roles.filter((role) => role.id !== guild.id).length) },
      {
        label: "Niveau de sécurité",
        value: securityLevel({
          administrator: (base & ADMINISTRATOR) !== 0,
          manages: (base & MANAGES) !== 0,
          mentionsEveryone: (base & MENTION_EVERYONE) !== 0,
        }),
      },
    ],
    buttons: [rerunButton("/stats serveur", "Activité du serveur")],
  });
}

function wantedUser(args: string, scope: Scope): Id | null {
  const state = get(app);
  const text = args.trim();
  if (text === "") {
    return state.user?.id ?? null;
  }
  const tagged = /^<@!?(\d{1,20})>$/.exec(text);
  if (tagged !== null) {
    return tagged[1];
  }
  const name = text.replace(/^@/, "").toLowerCase();
  const pool = scope.dmId === null
    ? state.members
    : (state.dms.find((channel) => channel.id === scope.dmId)?.recipients ?? []);
  const found = pool.find(
    (user) => user.username.toLowerCase() === name || (user.display_name ?? "").toLowerCase() === name,
  );
  return found?.id ?? null;
}

async function userInfo(scope: Scope, args: string): Promise<EchoDraft> {
  const state = get(app);
  const locale = readerLocale();
  const userId = wantedUser(args, scope);
  const user = userId === null ? null : findUser(state, userId);
  if (userId === null || user === null) {
    return draft("warning", "Membre introuvable", "Mentionnez un membre de ce salon : /userinfo @pseudo.", { command: "userinfo" });
  }
  const roles = scope.guildId === null
    ? []
    : (state.memberRoles[userId] ?? [])
        .map((roleId) => state.roles.find((role) => role.id === roleId)?.name ?? null)
        .filter((name): name is string => name !== null);
  let joined = "—";
  if (scope.guildId !== null) {
    try {
      const since = await request<{ joined_at: number }>(
        "GET",
        `/guilds/${idSegment(scope.guildId)}/members/${idSegment(userId)}/joined`,
      );
      joined = new Date(since.joined_at * 1000).toLocaleDateString(locale, { dateStyle: "long" });
    } catch {
      joined = "inconnue";
    }
  }
  const created = snowflakeDate(userId, RCORD_EPOCH_MS);
  const badge = user.system === true ? "Système (compte officiel)" : user.bot === true ? "Robot" : "Aucun";
  const presence = state.presences[userId] ?? "offline";
  const labels: Record<string, string> = { online: "En ligne", idle: "Absent", dnd: "Ne pas déranger", offline: "Hors ligne" };
  return draft("info", displayName(user, userId), `@${user.username}`, {
    command: "userinfo",
    fields: [
      { label: "Compte créé le", value: created === null ? "inconnu" : created.toLocaleDateString(locale, { dateStyle: "long" }) },
      ...(scope.guildId === null ? [] : [{ label: "Arrivée sur le serveur", value: joined }]),
      ...(scope.guildId === null ? [] : [{ label: "Rôles", value: roles.length === 0 ? "aucun" : roles.join(", ") }]),
      { label: "Statut", value: labels[presence] ?? presence },
      { label: "Badge", value: badge },
    ],
  });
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
  return cspViolations === 0 ? `active (${origin}), aucune violation` : `active (${origin}), ${cspViolations} violation(s) bloquée(s)`;
}

async function diagnostics(scope: Scope): Promise<EchoDraft> {
  const state = get(app);
  const status = await serverStatus();
  const voice = state.voice;
  const transport = !voice.connected
    ? null
    : voice.transport === "relay"
      ? "Relais WebSocket"
      : voice.mode === "p2p"
        ? "Pair-à-pair"
        : "SFU";
  const input: DiagnosticsInput = {
    clientVersion: CLIENT_VERSION,
    serverVersion: status?.version ?? null,
    serverUptimeSecs: status?.uptime_secs ?? null,
    userAgent: navigator.userAgent,
    desktop: DESKTOP,
    voiceTransport: transport,
    voiceMode: voice.connected ? (voice.muted ? "micro coupé" : "micro actif") : null,
    microphone: await microphoneState(),
    speakers: voice.deafened ? "casque coupé" : "active",
    csp: cspState(),
    online: navigator.onLine,
    gatewayStatus: state.gatewayStatus,
    language: navigator.language,
    screen: `${window.screen.width}×${window.screen.height} à ${window.devicePixelRatio}x`,
  };
  return draft("diagnostic", "Diagnostic du client", "Fiche technique de cette session. Le rapport copié masque jetons, adresses e-mail, cookies, identifiants et adresses IP.", {
    command: "diagnostics",
    fields: diagnosticsFields(input).map((field) => (field.label === "Navigateur" ? { ...field, value: field.value.slice(0, 160) } : field)),
    report: diagnosticsReport(input),
    action: { kind: "copy-report", label: "Copier le rapport anonymisé" },
    footer: scope.dmId === null ? null : "Le rapport ne contient rien de cette conversation.",
  });
}

function anchorMessage(scope: Scope): Id | null {
  const state = get(app);
  if (scope.dmId !== null) {
    return state.activeDmId === scope.dmId ? (state.dmMessages.at(-1)?.id ?? null) : null;
  }
  return state.activeChannelId === scope.channelId ? ([...state.messages].reverse().find((message) => message.thread_id === undefined)?.id ?? null) : null;
}

async function savedAnchor(text: string): Promise<{ dmId: Id; messageId: Id } | null> {
  const { ensureSavedNotes } = await import("./savedNotes");
  const notes = await ensureSavedNotes();
  if (notes === null) {
    return null;
  }
  const posted = await request<DmMessage>("POST", `/dms/${idSegment(notes.id)}/messages`, { content: text });
  return { dmId: notes.id, messageId: posted.id };
}

async function remind(scope: Scope, args: string): Promise<EchoDraft> {
  const now = Date.now();
  const zone = localZone();
  const when = parseWhen(args, now, zone);
  if (!when.ok) {
    return draft("warning", "Rappel non créé", `${when.error} Exemple : /remind demain 9h appeler Paul.`, { command: "remind" });
  }
  const note = clipChars(args.trim().split(/\s+/).slice(when.used).join(" "), 256);
  if (note === "") {
    return draft("warning", "Rappel non créé", "Ajoutez une note après le moment : /remind dans 20m sortir le linge.", { command: "remind" });
  }
  const label = whenLabel(when.at, now, readerLocale(), zone);
  try {
    const { createReminder } = await import("./reminders");
    let target: ReminderTarget;
    let fallback = false;
    const messageId = anchorMessage(scope);
    if (messageId !== null) {
      target = scope.dmId !== null
        ? { kind: "dm", dmId: scope.dmId, messageId }
        : { kind: "channel", guildId: scope.guildId, channelId: scope.channelId ?? "", messageId };
    } else {
      const anchor = await savedAnchor(`⏰ ${note}`);
      if (anchor === null) {
        return draft("warning", "Rappel non créé", "Messages enregistrés n'a pas pu être ouvert pour y accrocher le rappel.", { command: "remind" });
      }
      target = { kind: "dm", dmId: anchor.dmId, messageId: anchor.messageId };
      fallback = true;
    }
    await createReminder(target, when.at, note);
    return draft("success", "Rappel programmé", `Echo vous le rappellera **${label}** (${timestampToken(when.at, "R")}) : ${note}`, {
      command: "remind",
      footer: fallback
        ? "Rien à quoi l'accrocher ici : le rappel est rattaché à une note de Messages enregistrés."
        : "Le rappel est rattaché au dernier message de ce fil. Retrouvez-le dans la boîte de réception.",
      buttons: fallback ? [{ kind: "open-saved", label: "Ouvrir Messages enregistrés", payload: "" }] : [],
    });
  } catch (failure) {
    return draft("warning", "Rappel non créé", failure instanceof Error ? failure.message : "Le serveur a refusé le rappel.", { command: "remind" });
  }
}

async function noteCommand(scope: Scope, args: string): Promise<EchoDraft> {
  const text = args.trim();
  if (text === "") {
    return draft("warning", "Note vide", "Usage : /note <texte>, par exemple /note acheter du pain.", { command: "note" });
  }
  if ([...text].length > NOTE_MAX_CHARS) {
    return draft("warning", "Note trop longue", `Une note tient en ${NOTE_MAX_CHARS} caractères au plus.`, { command: "note" });
  }
  const state = get(app);
  const channel = scope.channelId === null ? null : state.channels.find((entry) => entry.id === scope.channelId);
  const origin = channel === undefined || channel === null ? "" : `\n-# Noté depuis <#${channel.id}>`;
  try {
    const anchor = await savedAnchor(`${text}${origin}`);
    if (anchor === null) {
      return draft("warning", "Note non enregistrée", "Messages enregistrés n'a pas pu être ouvert.", { command: "note" });
    }
    return draft("success", "Note enregistrée", `Rangée dans **Messages enregistrés** : ${plainEcho(clipChars(text, 120))}`, {
      command: "note",
      buttons: [{ kind: "open-saved", label: "Ouvrir Messages enregistrés", payload: "" }],
    });
  } catch (failure) {
    return draft("warning", "Note non enregistrée", failure instanceof ApiError && failure.status === 429 ? "Trop d'envois : réessayez dans quelques secondes." : "Le serveur a refusé la note.", { command: "note" });
  }
}

async function statusCommand(args: string): Promise<EchoDraft> {
  const parsed = parseStatus(args);
  if (!parsed.ok) {
    return draft("warning", "Statut inchangé", parsed.error, { command: "status" });
  }
  const state = get(app);
  const userId = state.user?.id ?? null;
  const status = parsed.status;
  if (status.kind === "show") {
    const custom = userId === null ? null : richOf(state, userId).customStatus;
    const labels: Record<string, string> = { online: "En ligne", idle: "Absent", dnd: "Ne pas déranger", offline: "Invisible" };
    return draft("info", "Votre statut", `Présence : **${labels[state.selfStatus] ?? state.selfStatus}**.`, {
      command: "status",
      fields: [
        { label: "Statut personnalisé", value: custom?.text ?? "aucun" },
        ...(custom?.expires_at === null || custom?.expires_at === undefined ? [] : [{ label: "Expire", value: formatTimestamp(custom.expires_at, "R", Date.now(), { locale: readerLocale() }) }]),
      ],
      footer: "Exemples : /status En réunion 1h, /status occupé, /status off.",
    });
  }
  if (status.kind === "presence") {
    setPresenceStatus(status.status);
    return draft("success", "Présence mise à jour", `Vous êtes maintenant **${status.label}**.`, { command: "status" });
  }
  if (status.kind === "clear") {
    const refused = await applyCustomStatus(null);
    return refused === null ? draft("success", "Statut effacé", "Votre statut personnalisé a été retiré.", { command: "status" }) : draft("warning", "Statut inchangé", refused, { command: "status" });
  }
  const expires = status.durationSecs === null ? null : Math.floor(Date.now() / 1000) + status.durationSecs;
  const refused = await applyCustomStatus({ text: status.text, emoji: null, expires_at: expires });
  if (refused !== null) {
    return draft("warning", "Statut inchangé", refused, { command: "status" });
  }
  return draft("success", "Statut mis à jour", `Votre statut est maintenant : ${plainEcho(status.text)}${expires === null ? "" : `, jusqu'à ${timestampToken(expires, "t")}`}.`, { command: "status" });
}

function diceDraft(args: string): EchoDraft {
  const rolled = rollFormula(args, secureRandom);
  if (!rolled.ok) {
    return draft("warning", "Lancer impossible", rolled.error, { command: "roll" });
  }
  const label = formulaLabel(rolled.roll);
  const spec = rolled.roll.spec;
  return draft("success", rolled.roll.mode === "advantage" ? "Lancer avec avantage" : rolled.roll.mode === "disadvantage" ? "Lancer avec désavantage" : "Lancer de dés", label, {
    command: "roll",
    footer: "Tirage local et équitable (générateur cryptographique), visible uniquement par vous.",
    buttons: [rerunButton(`/roll ${spec}`), copyButton(label), shareButton(`🎲 ${label}`)],
  });
}

function coinDraft(args: string): EchoDraft {
  const wanted = args.trim() === "" ? 1 : Number(args.trim());
  if (!Number.isInteger(wanted) || wanted < 1 || wanted > 100) {
    return draft("warning", "Pile ou face", "Usage : /coin ou /coin 10 (de 1 à 100 lancers).", { command: "coinflip" });
  }
  const result = coinFlips(wanted, secureRandom);
  const text = wanted === 1 ? `Résultat : **${result.flips[0]}**` : `**${result.pile}** pile et **${result.face}** face sur ${wanted} lancers.`;
  const shared = wanted === 1 ? `🪙 ${result.flips[0]}` : `🪙 ${result.pile} pile, ${result.face} face (${wanted} lancers)`;
  return draft("success", "Pile ou face", text, {
    command: "coinflip",
    fields: wanted > 1 && wanted <= 20 ? [{ label: "Lancers", value: result.flips.join(", ") }] : [],
    footer: "Résultat local, visible uniquement par vous.",
    buttons: [rerunButton(wanted === 1 ? "/coin" : `/coin ${wanted}`), shareButton(shared)],
  });
}

function pickDraft(args: string): EchoDraft {
  const choices = parseChoices(args);
  if (choices.length < 2) {
    return draft("warning", "Tirage impossible", "Donnez au moins deux choix : /pick pizza, sushi, burger.", { command: "pick" });
  }
  if (choices.length > PICK_MAX_CHOICES) {
    return draft("warning", "Tirage impossible", `${PICK_MAX_CHOICES} choix au plus.`, { command: "pick" });
  }
  const chosen = choices[randomIndex(choices.length, secureRandom)];
  return draft("success", "Echo a choisi", `**${plainEcho(chosen)}**, parmi ${choices.length} choix.`, {
    command: "pick",
    fields: [{ label: "Choix possibles", value: choices.join(" · ") }],
    buttons: [rerunButton(`/pick ${choices.join(", ")}`, "Tirer à nouveau"), shareButton(`🎯 ${chosen} (tiré au sort parmi ${choices.join(", ")})`)],
  });
}

function voiceNames(): string[] {
  const state = get(app);
  const channelId = state.voice.connected ? state.voice.channelId : null;
  if (channelId === null) {
    return [];
  }
  return Object.entries(state.voiceStates)
    .filter(([, presence]) => presence.channelId === channelId)
    .map(([userId]) => displayName(findUser(state, userId), userId));
}

function teamDraft(args: string): EchoDraft {
  const parsed = parseTeam(args);
  const fromVoice = parsed.names.length === 0;
  const names = fromVoice ? voiceNames() : parsed.names;
  if (names.length < 2) {
    return draft("warning", "Équipes impossibles", fromVoice
      ? "Rejoignez un salon vocal avec au moins une autre personne, ou donnez les noms : /team 2 Alice, Bob, Carol, Dan."
      : "Il faut au moins deux noms.", { command: "team" });
  }
  if (parsed.teams < 2 || parsed.teams > Math.min(10, names.length)) {
    return draft("warning", "Équipes impossibles", `De 2 à ${Math.min(10, names.length)} équipes pour ${names.length} personnes.`, { command: "team" });
  }
  const teams = splitTeams(names, parsed.teams, secureRandom);
  const lines = teams.map((team, index) => `Équipe ${index + 1} : ${team.join(", ")}`);
  return draft("success", `${teams.length} équipes`, fromVoice ? `Répartition des ${names.length} personnes du salon vocal.` : `Répartition de ${names.length} personnes.`, {
    command: "team",
    fields: teams.map((team, index) => ({ label: `Équipe ${index + 1}`, value: team.join(", ") })),
    buttons: [rerunButton(fromVoice ? `/team ${parsed.teams}` : `/team ${parsed.teams} ${names.join(", ")}`, "Mélanger à nouveau"), shareButton(`👥 ${lines.join(" · ")}`)],
  });
}

function oracleDraft(args: string): EchoDraft {
  const question = args.trim();
  if (question === "") {
    return draft("warning", "Posez une question", "Usage : /oracle Est-ce que je vais gagner ?", { command: "oracle" });
  }
  const answer = ORACLE_ANSWERS[randomIndex(ORACLE_ANSWERS.length, secureRandom)];
  return draft("info", "L'oracle a parlé", `« ${plainEcho(clipChars(question, 200))} » → **${answer}**`, {
    command: "oracle",
    buttons: [rerunButton(`/oracle ${question}`, "Redemander"), shareButton(`🔮 ${clipChars(question, 200)} → ${answer}`)],
  });
}

function passwordDraft(args: string): EchoDraft {
  const parsed = parsePassword(args);
  if (!parsed.ok) {
    return draft("warning", "Mot de passe", parsed.error, { command: "password" });
  }
  const secret = makePassword(parsed.length, parsed.symbols, secureRandom);
  return draft("security", "Mot de passe généré", `\`${secret}\``, {
    command: "password",
    footer: "Généré sur cet appareil par le générateur cryptographique du navigateur, jamais envoyé ni enregistré. Masquez ce message après l'avoir copié.",
    buttons: [copyButton(secret), rerunButton(`/password ${parsed.length}${parsed.symbols ? "" : " simple"}`, "Un autre")],
  });
}

async function ask(scope: Scope, args: string): Promise<void> {
  const question = args.trim();
  if (question === "") {
    pushIn(scope, draft("warning", "Question vide", "Usage : /ask <question>.", { command: "ask" }));
    return;
  }
  const thinking = pushIn(scope, draft("info", "Echo réfléchit…", clipChars(question, 200), { command: "ask" }));
  if (thinking === null) {
    return;
  }
  replaceIn(scope, thinking.id, { ...draft("info", "Echo réfléchit…", clipChars(question, 200), { command: "ask" }), buttons: [{ kind: "cancel", label: "Annuler", payload: thinking.id }] });
  try {
    const answer = await askCompanion(clipChars(question, ASK_MAX_CHARS));
    if (cancelled.delete(thinking.id)) {
      return;
    }
    replaceIn(scope, thinking.id, draft("info", "Réponse d'Echo", answer.answer, {
      command: "ask",
      footer: `Réponse générée localement par ${answer.model}${answer.truncated ? " (tronquée à 2 000 caractères)" : ""}.`,
      buttons: [copyButton(answer.answer)],
    }));
  } catch (failure) {
    if (cancelled.delete(thinking.id)) {
      return;
    }
    const status = failure instanceof ApiError ? failure.status : 0;
    if (status === 404) {
      aiSwitchedOff();
    }
    const message = status === 429
      ? "Limite atteinte : 5 questions par minute. Réessayez dans un instant."
      : status === 404
        ? "L'IA locale vient d'être désactivée par l'administration."
        : "Le moteur d'IA local de l'instance ne répond pas pour le moment.";
    replaceIn(scope, thinking.id, draft("warning", "Pas de réponse", message, { command: "ask" }));
  }
}

function secretHere(scope: Scope): boolean {
  return scope.dmId !== null && get(app).dms.find((channel) => channel.id === scope.dmId)?.is_encrypted === true;
}

export async function runEcho(context: EchoContext, content: string): Promise<EchoOutcome> {
  const scope: Scope = { ...context, epoch: echoEpoch() };
  const namespaced = isNamespaced(content);
  let parsed = parseEchoCommand(content, get(askEnabled));
  if (parsed === null) {
    const wanted = parseEchoCommand(content, true);
    if (wanted !== null && isAiCommand(wanted.name)) {
      const ready = (await serverStatus())?.ask_enabled === true;
      if (!ready) {
        pushIn(scope, draft("info", "IA locale non activée", `L'administration de cette instance n'a pas branché d'IA locale : /${wanted.name} n'est pas disponible et rien n'a été envoyé.`, { command: wanted.name }));
        return { kind: "handled" };
      }
      parsed = wanted;
    } else if (namespaced) {
      const typed = content.trim().split(/\s+/)[1] ?? "";
      pushIn(scope, helpDraft(typed, get(askEnabled), []));
      return { kind: "handled" };
    } else {
      return { kind: "none" };
    }
  }
  const { name, args } = parsed;
  if (secretHere(scope) && !allowedInSecret(name)) {
    pushIn(scope, draft("security", "Conversation secrète", `/${name} enverrait au serveur, en clair, du texte tapé ici : Echo le refuse dans une conversation chiffrée de bout en bout. Rien n'a été envoyé.`, { command: name }));
    return { kind: "handled" };
  }
  switch (name) {
    case "clear":
      clearEcho(scope.key);
      return { kind: "handled" };
    case "help":
      pushIn(scope, helpDraft(args, get(askEnabled), botCommands(scope.guildId)));
      void serverStatus();
      return { kind: "handled" };
    case "ping":
      void ping(scope);
      return { kind: "handled" };
    case "serverinfo":
      pushIn(scope, serverInfo(scope));
      return { kind: "handled" };
    case "userinfo":
      pushIn(scope, await userInfo(scope, args));
      return { kind: "handled" };
    case "diagnostics":
      pushIn(scope, await diagnostics(scope));
      return { kind: "handled" };
    case "roll":
      pushIn(scope, diceDraft(args));
      return { kind: "handled" };
    case "coinflip":
      pushIn(scope, coinDraft(args));
      return { kind: "handled" };
    case "pick":
      pushIn(scope, pickDraft(args));
      return { kind: "handled" };
    case "team":
      pushIn(scope, teamDraft(args));
      return { kind: "handled" };
    case "oracle":
      pushIn(scope, oracleDraft(args));
      return { kind: "handled" };
    case "remind":
      pushIn(scope, await remind(scope, args));
      return { kind: "handled" };
    case "status":
      pushIn(scope, await statusCommand(args));
      return { kind: "handled" };
    case "ask":
      void ask(scope, args);
      return { kind: "handled" };
    case "recap":
      void recapCommand(scope, args);
      return { kind: "handled" };
    case "stats":
      pushIn(scope, await statsCommand(scope, args));
      return { kind: "handled" };
    case "afk": {
      const answer = await afkCommand(args);
      if (answer !== null) {
        pushIn(scope, answer);
      }
      return { kind: "handled" };
    }
    case "note":
      pushIn(scope, await noteCommand(scope, args));
      return { kind: "handled" };
    case "calc":
      pushIn(scope, calcDraft(args));
      return { kind: "handled" };
    case "convert":
      pushIn(scope, convertDraft(args));
      return { kind: "handled" };
    case "rate":
      pushIn(scope, rateDraft(args));
      return { kind: "handled" };
    case "time":
      pushIn(scope, timeDraft(args));
      return { kind: "handled" };
    case "password":
      pushIn(scope, passwordDraft(args));
      return { kind: "handled" };
    case "timer":
      pushIn(scope, timerCommand(scope, args));
      return { kind: "handled" };
    case "pomodoro":
      pushIn(scope, pomodoroCommand(scope, args));
      return { kind: "handled" };
    case "poll": {
      const poll = parsePoll(args);
      if (!poll.ok) {
        pushIn(scope, draft("warning", "Sondage non créé", poll.error, { command: "poll" }));
        return { kind: "handled" };
      }
      return { kind: "poll", draft: { question: poll.question, answers: poll.answers, allow_multiselect: false } };
    }
    default: {
      const text = chatText(name, args);
      return text.ok ? { kind: "send", content: text.content } : { kind: "error", message: text.error };
    }
  }
}

export function threadOutcome(content: string): EchoOutcome {
  const parsed = parseEchoCommand(content, true);
  if (parsed === null) {
    return isNamespaced(content) ? { kind: "error", message: "Les commandes d'Echo s'utilisent dans le salon ou la conversation, pas dans un fil." } : { kind: "none" };
  }
  const text = chatText(parsed.name, parsed.args);
  if (text.ok) {
    return { kind: "send", content: text.content };
  }
  return { kind: "error", message: `/${parsed.name} s'utilise dans le salon ou la conversation, pas dans un fil : rien n'a été envoyé.` };
}

function contextOf(key: string): EchoContext {
  const [kind, id = ""] = key.split(":");
  if (kind === "dm") {
    return { key, guildId: null, channelId: null, dmId: id };
  }
  const channel = get(app).channels.find((entry) => entry.id === id);
  return { key, guildId: channel?.guild_id ?? get(app).activeGuildId, channelId: id, dmId: null };
}

export async function pressButton(key: string, messageId: string, button: EchoButton): Promise<string | null> {
  switch (button.kind) {
    case "copy":
      try {
        await navigator.clipboard.writeText(button.payload);
        return "Copié";
      } catch {
        return "Copie refusée";
      }
    case "share":
      composerInsert.set({ key, text: button.payload, nonce: Date.now(), submit: true });
      return "Envoyé au compositeur";
    case "rerun": {
      const outcome = await runEcho(contextOf(key), button.payload);
      return outcome.kind === "handled" ? null : "Commande indisponible";
    }
    case "help":
      replaceEcho(key, messageId, helpDraft(button.payload, get(askEnabled), botCommands(contextOf(key).guildId)));
      return null;
    case "timer-pause":
      pauseEchoTimer(button.payload);
      return "En pause";
    case "timer-resume":
      resumeEchoTimer(button.payload);
      return "Repris";
    case "timer-stop":
      cancelTimer(button.payload);
      return "Arrêté";
    case "timer-extend": {
      const [id = "", ms = "0"] = button.payload.split("|");
      extendEchoTimer(id, Number(ms));
      return "Prolongé";
    }
    case "jump": {
      const parts = button.payload.split(":");
      if (parts[0] === "dm") {
        await revealDmMessage(parts[1] ?? "", parts[2] ?? "");
      } else {
        await revealMessage(parts[1] === "" ? null : (parts[1] ?? null), parts[2] ?? "", parts[3] ?? "");
      }
      return null;
    }
    case "ai-recap": {
      const context = contextOf(key);
      await aiRecap({ ...context, epoch: echoEpoch() }, Number(button.payload) || 20);
      return null;
    }
    case "cancel":
      cancelled.add(button.payload);
      replaceEcho(key, button.payload, draft("info", "Demande annulée", "Echo ignorera la réponse de l'IA locale.", { command: "ask" }));
      return null;
    case "open-saved": {
      const { openSavedNotes } = await import("./savedNotes");
      await openSavedNotes();
      return null;
    }
    case "afk-off":
      try {
        await request<void>("DELETE", "/users/@me/afk");
        return "Absence terminée";
      } catch {
        return "Refusé";
      }
  }
}

export function explainDmRefusal(kind: "channel" | "dm", id: Id, userId: Id, failure: unknown): void {
  const state = get(app);
  const error = failure instanceof ApiError ? failure : null;
  const peer = findUser(state, userId);
  pushEcho(echoKey(kind, id), failureCard({
    status: error?.status ?? 403,
    code: error?.code ?? null,
    message: error?.message ?? "",
    retryAfter: null,
    place: "dm",
    blockedByMe: state.relationships.some((entry) => entry.user.id === userId && entry.kind === "blocked"),
    peerName: displayName(peer, userId),
    maxFileBytes: null,
    now: Date.now(),
    locale: readerLocale(),
  }));
}

export function explainFailure(kind: "channel" | "dm" | "call", id: Id, failure: unknown): void {
  const state = get(app);
  const error = failure instanceof ApiError ? failure : null;
  const channel = kind !== "channel" ? (state.dms.find((entry) => entry.id === id) ?? null) : null;
  const peer = channel === null || channel.is_group ? null : (channel.recipients.find((user) => user.id !== state.user?.id) ?? null);
  const blockedByMe = peer !== null && state.relationships.some((entry) => entry.user.id === peer.id && entry.kind === "blocked");
  pushEcho(echoKey(kind === "call" ? "dm" : kind, id), failureCard({
    status: error?.status ?? 0,
    code: error?.code ?? null,
    message: error?.message ?? (failure instanceof Error ? failure.message : ""),
    retryAfter: error?.retryAfter ?? null,
    place: kind,
    blockedByMe,
    peerName: peer === null ? null : displayName(peer, peer.id),
    maxFileBytes: state.instance?.max_file_bytes ?? null,
    now: Date.now(),
    locale: readerLocale(),
  }));
}
