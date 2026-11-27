import { get, writable } from "svelte/store";
import { ApiError, idSegment, request } from "./api";
import type { Id, PollDraft } from "./api";
import { AFK_REASON_MAX, ASK_MAX_CHARS, CLIENT_VERSION, RCORD_EPOCH_MS, TIMER_MAX_ACTIVE, afkNoticeDraft, appendCapped, chatText, coinFlip, diagnosticsFields, diagnosticsReport, draft, durationLabel, failureCard, helpDraft, isAiCommand, latencyLabel, parseEchoCommand, parsePoll, parseRecapCount, parseTimer, plainEcho, rollDice, rollLabel, securityLevel, snowflakeDate, splitRemind, statsDraft } from "./companion";
import type { DiagnosticsInput, EchoDraft, EchoMessage } from "./companion";
import { uiIntent } from "./contextMenu";
import { displayNow } from "./displayPrefs";
import { echoFeed, echoKey, echoTimers } from "./echoFeed";
import { calculate, convertUnits, convertZone, formatNumber, looksLikeClock } from "./echoMath";
import { displayName, localeTag } from "./format";
import { showSystemNotification } from "./notify";
import type { ReminderTarget } from "./panels";
import { ADMINISTRATOR, MANAGE_CHANNELS, MANAGE_GUILD, MANAGE_MESSAGES, MANAGE_WEBHOOKS, MENTION_EVERYONE } from "./permissions";
import { DESKTOP } from "./platform";
import { commandLists } from "./slashCommands";
import { app, findUser, gatewayLatency, playFx, setCustomStatus } from "./store";
import { askCompanion, companionStatus, fetchStats, requestRecap, setAfk } from "./systemApi";
import type { CompanionStatus } from "./systemApi";
import { timestampToken } from "./timestamps";

export type EchoContext = { key: string; guildId: Id | null; channelId: Id | null; dmId: Id | null };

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
  users: { user_id: Id; reason: string; since: number }[];
};

const STATUS_TTL_MS = 60_000;
const MANAGES = MANAGE_GUILD | MANAGE_CHANNELS | MANAGE_MESSAGES | MANAGE_WEBHOOKS;

let sequence = 0;
const timerHandles = new Map<string, ReturnType<typeof setTimeout>>();
let cachedStatus: { value: CompanionStatus; at: number } | null = null;
let cspViolations = 0;

export const askEnabled = writable(false);

echoTimers.subscribe((list) => {
  for (const [id, handle] of timerHandles) {
    if (!list.some((timer) => timer.id === id)) {
      clearTimeout(handle);
      timerHandles.delete(id);
    }
  }
});

if (typeof document !== "undefined") {
  document.addEventListener("securitypolicyviolation", () => {
    cspViolations += 1;
  });
}

export function pushEcho(key: string, entry: EchoDraft): EchoMessage {
  sequence += 1;
  const message: EchoMessage = { ...entry, id: `echo-${Date.now()}-${sequence}`, createdAt: Date.now() };
  echoFeed.update((feed) => ({ ...feed, [key]: appendCapped(feed[key] ?? [], message) }));
  return message;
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

function ringTimer(id: string): void {
  timerHandles.delete(id);
  const timer = get(echoTimers).find((entry) => entry.id === id);
  if (timer === undefined) {
    return;
  }
  echoTimers.update((list) => list.filter((entry) => entry.id !== id));
  playFx("timer");
  showSystemNotification({ title: "Minuteur terminé", body: timer.label, tag: `rcord-timer-${id}` });
  pushEcho(timer.key, draft("success", "Minuteur terminé", `**${plainEcho(timer.label)}** est arrivé à échéance.`, { command: "timer" }));
}

export function startTimer(key: string, secs: number, label: string): EchoDraft {
  if (get(echoTimers).length >= TIMER_MAX_ACTIVE) {
    return draft("warning", "Trop de minuteurs", `${TIMER_MAX_ACTIVE} minuteurs au plus en même temps : arrêtez-en un avant d'en lancer un autre.`, { command: "timer" });
  }
  sequence += 1;
  const id = `timer-${Date.now()}-${sequence}`;
  const endsAt = Date.now() + secs * 1000;
  echoTimers.update((list) => [...list, { id, label, endsAt, key }]);
  timerHandles.set(id, setTimeout(() => ringTimer(id), secs * 1000));
  return draft("success", "Minuteur lancé", `**${plainEcho(label)}** sonnera dans ${durationLabel(secs)}.`, {
    command: "timer",
    until: endsAt,
    footer: "Minuteur local à cet appareil : il s'arrête si vous fermez rcord.",
  });
}

export function cancelTimer(id: string): void {
  echoTimers.update((list) => list.filter((entry) => entry.id !== id));
}

function readerLocale(): string {
  return localeTag(displayNow().locale);
}

function calcDraft(args: string): EchoDraft {
  const result = calculate(args);
  if (!result.ok) {
    return draft("warning", "Calcul impossible", result.error, { command: "calc" });
  }
  const shown = args.trim().replace(/`/g, "");
  return draft("success", "Calcul", `\`${shown}\` = **${formatNumber(result.value, readerLocale())}**`, {
    command: "calc",
    footer: "Calcul local, sans évaluation de code.",
  });
}

function convertDraft(args: string): EchoDraft {
  const words = args.trim().split(/\s+/).filter((word) => word !== "");
  if (words.length !== 3) {
    return draft("warning", "Conversion impossible", "Usage : /convert <valeur> <source> <cible>, par exemple /convert 12 km mi, /convert 20 c f ou /convert 18:30 Europe/Paris America/New_York.", { command: "convert" });
  }
  const [value, from, to] = words;
  const locale = readerLocale();
  if (looksLikeClock(value)) {
    const zone = convertZone(value, from, to, Date.now(), locale, Intl.DateTimeFormat().resolvedOptions().timeZone);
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
    });
  }
  const unit = convertUnits(value, from, to);
  if (!unit.ok) {
    return draft("warning", "Conversion impossible", unit.error, { command: "convert" });
  }
  return draft("success", "Conversion", `${formatNumber(unit.value, locale)} ${unit.from} = **${formatNumber(unit.result, locale)} ${unit.to}**`, {
    command: "convert",
    footer: "Conversion locale.",
  });
}

async function afk(args: string): Promise<EchoDraft> {
  const reason = args.trim().replace(/\s+/g, " ");
  if ([...reason].length > AFK_REASON_MAX) {
    return draft("warning", "Raison trop longue", `La raison tient en ${AFK_REASON_MAX} caractères au plus.`, { command: "afk" });
  }
  try {
    const status = await setAfk(reason);
    return draft("success", "Vous êtes absent", status.reason === ""
      ? "Echo préviendra quiconque vous mentionne dans un salon partagé."
      : `Echo préviendra quiconque vous mentionne : ${plainEcho(status.reason)}`, {
      command: "afk",
      footer: "Votre statut passe à Absent et s'efface dès votre prochain message.",
    });
  } catch (failure) {
    return draft("warning", "Statut inchangé", failure instanceof Error ? failure.message : "Le serveur a refusé le statut absent.", { command: "afk" });
  }
}

async function stats(): Promise<EchoDraft> {
  try {
    return statsDraft(await fetchStats());
  } catch (failure) {
    return draft("warning", "Statistiques indisponibles", failure instanceof ApiError && failure.status === 429
      ? "Trop de demandes : réessayez dans une minute."
      : "Le serveur n'a pas pu calculer vos statistiques.", { command: "stats" });
  }
}

async function recap(context: EchoContext, args: string): Promise<void> {
  const count = parseRecapCount(args);
  if (count === null) {
    pushEcho(context.key, draft("warning", "Nombre de messages", "Usage : /recap, /recap 20 ou /recap 50.", { command: "recap" }));
    return;
  }
  const state = get(app);
  if (context.dmId !== null && state.dms.find((channel) => channel.id === context.dmId)?.is_encrypted === true) {
    pushEcho(context.key, draft("security", "Conversation secrète", "Echo ne résume jamais une conversation chiffrée de bout en bout : le serveur ne peut pas la lire.", { command: "recap" }));
    return;
  }
  const target = context.dmId !== null ? { dm_id: context.dmId } : context.channelId !== null ? { channel_id: context.channelId } : null;
  if (target === null) {
    pushEcho(context.key, draft("warning", "Rien à résumer", "/recap s'utilise dans un salon ou une conversation.", { command: "recap" }));
    return;
  }
  const thinking = pushEcho(context.key, draft("info", "Echo résume…", `Lecture des ${count} derniers messages.`, { command: "recap" }));
  try {
    const answer = await requestRecap(target, count);
    replaceEcho(context.key, thinking.id, draft("info", "Résumé de la conversation", answer.summary, {
      command: "recap",
      footer: `Résumé généré localement par ${answer.model} à partir de ${answer.message_count} message${answer.message_count > 1 ? "s" : ""}${answer.truncated ? " (tronqué)" : ""}.`,
    }));
  } catch (failure) {
    const error = failure instanceof ApiError ? failure : null;
    const message = error?.status === 404
      ? "L'IA locale n'est pas activée sur cette instance."
      : error?.code === 40069
        ? "Echo ne résume jamais une conversation chiffrée de bout en bout."
        : error?.status === 429
          ? "Limite atteinte : 5 demandes par minute. Réessayez dans un instant."
          : "Le moteur d'IA local de l'instance ne répond pas pour le moment.";
    replaceEcho(context.key, thinking.id, draft("warning", "Pas de résumé", message, { command: "recap" }));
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
    pushEcho(key, afkNoticeDraft(displayName(findUser(state, entry.user_id), entry.user_id), entry.reason, entry.since, Date.now()));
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

async function ping(context: EchoContext): Promise<void> {
  const placeholder = pushEcho(context.key, draft("diagnostic", "Mesure en cours…", "Echo interroge l'API, le gateway et la voix.", { command: "ping" }));
  const started = performance.now();
  const status = await serverStatus(true);
  const rest = status === null ? null : performance.now() - started;
  const gateway = await gatewayLatency();
  const state = get(app);
  const voice = state.voice.connected ? (state.voice.quality?.rttMs ?? null) : null;
  replaceEcho(context.key, placeholder.id, draft("diagnostic", "Pong !", "Latences mesurées à l'instant depuis ce client.", {
    command: "ping",
    fields: [
      { label: "API REST", value: latencyLabel(rest) },
      { label: "Gateway WebSocket", value: latencyLabel(gateway) },
      { label: "Voix", value: state.voice.connected ? latencyLabel(voice) : "pas d'appel en cours" },
      { label: "Version du serveur", value: status?.version ?? "inconnue" },
      { label: "Disponibilité", value: status === null ? "inconnue" : durationLabel(status.uptime_secs) },
    ],
  }));
}

function serverInfo(context: EchoContext): EchoDraft {
  const state = get(app);
  const guild = context.guildId === null ? null : (state.guilds.find((entry) => entry.id === context.guildId) ?? null);
  if (guild === null) {
    return draft("warning", "Pas de serveur ici", "/serverinfo s'utilise dans un salon de serveur.", { command: "serverinfo" });
  }
  const everyone = state.roles.find((role) => role.id === guild.id) ?? null;
  const base = everyone?.permissions ?? 0;
  const created = snowflakeDate(guild.id, RCORD_EPOCH_MS);
  const owner = findUser(state, guild.owner_id);
  return draft("info", guild.name, "Fiche du serveur, établie à partir de ce que vous pouvez voir.", {
    command: "serverinfo",
    fields: [
      { label: "Créé le", value: created === null ? "inconnu" : created.toLocaleDateString("fr-FR", { dateStyle: "long" }) },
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
  });
}

function wantedUser(args: string, context: EchoContext): Id | null {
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
  const pool = context.dmId === null
    ? state.members
    : (state.dms.find((channel) => channel.id === context.dmId)?.recipients ?? []);
  const found = pool.find(
    (user) => user.username.toLowerCase() === name || (user.display_name ?? "").toLowerCase() === name,
  );
  return found?.id ?? null;
}

async function userInfo(context: EchoContext, args: string): Promise<EchoDraft> {
  const state = get(app);
  const userId = wantedUser(args, context);
  const user = userId === null ? null : findUser(state, userId);
  if (userId === null || user === null) {
    return draft("warning", "Membre introuvable", "Mentionnez un membre de ce salon : /userinfo @pseudo.", { command: "userinfo" });
  }
  const roles = context.guildId === null
    ? []
    : (state.memberRoles[userId] ?? [])
        .map((roleId) => state.roles.find((role) => role.id === roleId)?.name ?? null)
        .filter((name): name is string => name !== null);
  let joined = "—";
  if (context.guildId !== null) {
    try {
      const since = await request<{ joined_at: number }>(
        "GET",
        `/guilds/${idSegment(context.guildId)}/members/${idSegment(userId)}/joined`,
      );
      joined = new Date(since.joined_at * 1000).toLocaleDateString("fr-FR", { dateStyle: "long" });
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
      { label: "Compte créé le", value: created === null ? "inconnu" : created.toLocaleDateString("fr-FR", { dateStyle: "long" }) },
      ...(context.guildId === null ? [] : [{ label: "Arrivée sur le serveur", value: joined }]),
      ...(context.guildId === null ? [] : [{ label: "Rôles", value: roles.length === 0 ? "aucun" : roles.join(", ") }]),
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

async function diagnostics(context: EchoContext): Promise<EchoDraft> {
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
    footer: context.dmId === null ? null : "Le rapport ne contient rien de cette conversation.",
  });
}

function anchorMessage(context: EchoContext): Id | null {
  const state = get(app);
  if (context.dmId !== null) {
    return state.activeDmId === context.dmId ? (state.dmMessages.at(-1)?.id ?? null) : null;
  }
  return state.activeChannelId === context.channelId ? (state.messages.at(-1)?.id ?? null) : null;
}

async function remind(context: EchoContext, args: string): Promise<EchoDraft> {
  const parsed = splitRemind(args);
  if (!parsed.ok) {
    return draft("warning", "Rappel non créé", parsed.error, { command: "remind" });
  }
  const messageId = anchorMessage(context);
  if (messageId === null) {
    return draft("warning", "Rappel non créé", "Un rappel s'attache à un message : il n'y a encore aucun message ici.", { command: "remind" });
  }
  const remindAt = Math.floor(Date.now() / 1000) + parsed.secs;
  try {
    const { createReminder } = await import("./reminders");
    const target: ReminderTarget = context.dmId !== null
      ? { kind: "dm", dmId: context.dmId, messageId }
      : { kind: "channel", guildId: context.guildId, channelId: context.channelId ?? "", messageId };
    await createReminder(target, remindAt, parsed.note);
    return draft("success", "Rappel programmé", `Echo vous le rappellera dans **${durationLabel(parsed.secs)}** : ${parsed.note}`, {
      command: "remind",
      footer: "Le rappel est rattaché au dernier message de ce fil. Retrouvez-le dans la boîte de réception.",
    });
  } catch (failure) {
    return draft("warning", "Rappel non créé", failure instanceof Error ? failure.message : "Le serveur a refusé le rappel.", { command: "remind" });
  }
}

async function customStatus(args: string): Promise<EchoDraft> {
  const text = args.trim().slice(0, 128);
  const saved = await setCustomStatus(text === "" ? null : { text, emoji: null, expires_at: null });
  if (!saved) {
    return draft("warning", "Statut inchangé", "Le serveur n'a pas accepté ce statut.", { command: "status" });
  }
  return text === ""
    ? draft("success", "Statut effacé", "Votre statut personnalisé a été retiré.", { command: "status" })
    : draft("success", "Statut mis à jour", `Votre statut est maintenant : ${text}`, { command: "status" });
}

async function ask(context: EchoContext, args: string): Promise<void> {
  const question = args.trim();
  if (question === "") {
    pushEcho(context.key, draft("warning", "Question vide", "Usage : /ask <question>.", { command: "ask" }));
    return;
  }
  const thinking = pushEcho(context.key, draft("info", "Echo réfléchit…", question.slice(0, 200), { command: "ask" }));
  try {
    const answer = await askCompanion(question.slice(0, ASK_MAX_CHARS));
    replaceEcho(context.key, thinking.id, draft("info", "Réponse d'Echo", answer.answer, {
      command: "ask",
      footer: `Réponse générée localement par ${answer.model}${answer.truncated ? " (tronquée à 2 000 caractères)" : ""}.`,
    }));
  } catch (failure) {
    const status = failure instanceof ApiError ? failure.status : 0;
    const message = status === 429
      ? "Limite atteinte : 5 questions par minute. Réessayez dans un instant."
      : status === 404
        ? "L'IA locale vient d'être désactivée par l'administration."
        : "Le moteur d'IA local de l'instance ne répond pas pour le moment.";
    replaceEcho(context.key, thinking.id, draft("warning", "Pas de réponse", message, { command: "ask" }));
  }
}

export async function runEcho(context: EchoContext, content: string): Promise<EchoOutcome> {
  const ready = (await serverStatus())?.ask_enabled === true;
  const parsed = parseEchoCommand(content, ready);
  if (parsed === null) {
    const wanted = parseEchoCommand(content, true)?.name ?? "";
    if (!ready && isAiCommand(wanted)) {
      pushEcho(context.key, draft("info", "IA locale non activée", `L'administration de cette instance n'a pas branché d'IA locale : /${wanted} n'est pas disponible et rien n'a été envoyé.`, { command: wanted }));
      return { kind: "handled" };
    }
    return { kind: "none" };
  }
  const { name, args } = parsed;
  switch (name) {
    case "clear":
      clearEcho(context.key);
      return { kind: "handled" };
    case "help":
      pushEcho(context.key, helpDraft(args, ready, botCommands(context.guildId)));
      return { kind: "handled" };
    case "ping":
      void ping(context);
      return { kind: "handled" };
    case "serverinfo":
      pushEcho(context.key, serverInfo(context));
      return { kind: "handled" };
    case "userinfo":
      pushEcho(context.key, await userInfo(context, args));
      return { kind: "handled" };
    case "diagnostics":
      pushEcho(context.key, await diagnostics(context));
      return { kind: "handled" };
    case "roll": {
      const rolled = rollDice(args, Math.random);
      pushEcho(context.key, rolled.ok
        ? draft("success", "Lancer de dés", rollLabel(rolled.roll), { command: "roll", footer: "Résultat local, visible uniquement par vous." })
        : draft("warning", "Lancer impossible", rolled.error, { command: "roll" }));
      return { kind: "handled" };
    }
    case "coinflip":
      pushEcho(context.key, draft("success", "Pile ou face", `Résultat : **${coinFlip(Math.random)}**`, {
        command: "coinflip",
        footer: "Résultat local, visible uniquement par vous.",
      }));
      return { kind: "handled" };
    case "remind":
      pushEcho(context.key, await remind(context, args));
      return { kind: "handled" };
    case "status":
      pushEcho(context.key, await customStatus(args));
      return { kind: "handled" };
    case "ask":
      void ask(context, args);
      return { kind: "handled" };
    case "recap":
      void recap(context, args);
      return { kind: "handled" };
    case "stats":
      pushEcho(context.key, await stats());
      return { kind: "handled" };
    case "afk":
      pushEcho(context.key, await afk(args));
      return { kind: "handled" };
    case "calc":
      pushEcho(context.key, calcDraft(args));
      return { kind: "handled" };
    case "convert":
      pushEcho(context.key, convertDraft(args));
      return { kind: "handled" };
    case "timer": {
      const parsedTimer = parseTimer(args);
      pushEcho(context.key, parsedTimer.ok
        ? startTimer(context.key, parsedTimer.secs, parsedTimer.label)
        : draft("warning", "Minuteur non lancé", parsedTimer.error, { command: "timer" }));
      return { kind: "handled" };
    }
    case "poll": {
      const poll = parsePoll(args);
      if (!poll.ok) {
        pushEcho(context.key, draft("warning", "Sondage non créé", poll.error, { command: "poll" }));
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
  }));
}

export function explainFailure(kind: "channel" | "dm", id: Id, failure: unknown): void {
  const state = get(app);
  const error = failure instanceof ApiError ? failure : null;
  const channel = kind === "dm" ? (state.dms.find((entry) => entry.id === id) ?? null) : null;
  const peer = channel === null || channel.is_group ? null : (channel.recipients.find((user) => user.id !== state.user?.id) ?? null);
  const blockedByMe = peer !== null && state.relationships.some((entry) => entry.user.id === peer.id && entry.kind === "blocked");
  pushEcho(echoKey(kind, id), failureCard({
    status: error?.status ?? 0,
    code: error?.code ?? null,
    message: error?.message ?? (failure instanceof Error ? failure.message : ""),
    retryAfter: error?.retryAfter ?? null,
    place: kind,
    blockedByMe,
    peerName: peer === null ? null : displayName(peer, peer.id),
    maxFileBytes: state.instance?.max_file_bytes ?? null,
    now: Date.now(),
  }));
}
