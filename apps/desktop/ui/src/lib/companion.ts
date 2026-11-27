export type EchoTone = "info" | "warning" | "security" | "diagnostic" | "success";

export type EchoActionKind = "open-privacy" | "open-sessions" | "open-blocked" | "copy-report" | "open-voice" | "open-appearance" | "open-keybinds";

export type EchoAction = { kind: EchoActionKind; label: string };

export type EchoField = { label: string; value: string };

export type EchoDraft = {
  tone: EchoTone;
  title: string;
  body: string;
  fields: EchoField[];
  footer: string | null;
  action: EchoAction | null;
  until: number | null;
  report: string | null;
  command: string | null;
};

export type EchoMessage = EchoDraft & { id: string; createdAt: number };

export type NativeGroup = "info" | "chat" | "fun" | "tools" | "ai";

export type NativeCommand = {
  name: string;
  usage: string;
  description: string;
  group: NativeGroup;
  sends: boolean;
};

export type ParsedCommand = { name: string; args: string };

export type EchoSegment = { kind: "text" | "bold" | "code"; text: string };

export type DiceRoll = { count: number; faces: number; modifier: number; rolls: number[]; total: number };

export type FailureInput = {
  status: number;
  code: number | null;
  message: string;
  retryAfter: number | null;
  place: "channel" | "dm";
  blockedByMe: boolean;
  peerName: string | null;
  maxFileBytes: number | null;
  now: number;
};

export type DiagnosticsInput = {
  clientVersion: string;
  serverVersion: string | null;
  serverUptimeSecs: number | null;
  userAgent: string;
  desktop: boolean;
  voiceTransport: string | null;
  voiceMode: string | null;
  microphone: string;
  speakers: string;
  csp: string;
  online: boolean;
  gatewayStatus: string;
  language: string;
  screen: string;
};

export type SecuritySignals = { administrator: boolean; manages: boolean; mentionsEveryone: boolean };

export const ECHO_NAME = "Echo";
export const CLIENT_VERSION = "0.1.0";
export const RCORD_EPOCH_MS = 1_767_225_600_000;
export const ECHO_LIMIT = 20;
export const DICE_MAX_COUNT = 20;
export const DICE_MIN_FACES = 2;
export const DICE_MAX_FACES = 1000;
export const DICE_MAX_MODIFIER = 1000;
export const REMIND_MIN_SECS = 60;
export const REMIND_MAX_SECS = 365 * 86_400;
export const ASK_MAX_CHARS = 1000;
export const POLL_QUESTION_MAX = 300;
export const POLL_ANSWER_MAX = 55;
export const POLL_MIN_ANSWERS = 2;
export const POLL_MAX_ANSWERS = 10;
export const TIMER_MIN_SECS = 5;
export const TIMER_MAX_SECS = 86_400;
export const TIMER_MAX_ACTIVE = 5;
export const TIMER_LABEL_MAX = 80;
export const AFK_REASON_MAX = 120;
export const RECAP_COUNTS: readonly number[] = [20, 50];
export const SHRUG = String.raw`¯\\\_(ツ)\_/¯`;
export const TABLEFLIP = "(╯°□°)╯︵ ┻━┻";
export const UNFLIP = "┬─┬ノ( º _ ºノ)";

const MARKDOWN_SPECIALS = /[\\*_~|`]/g;
const NAME_PATTERN = /^\/([a-z]{0,32})$/;
const COMMAND_PATTERN = /^\/([a-z]{1,32})(?:\s+([\s\S]*))?$/;
const DICE_PATTERN = /^(\d{1,3})?d(\d{1,5})(?:\s*([+-])\s*(\d{1,5}))?$/i;
const DURATION_PART = /(\d{1,6})\s*(secondes|seconde|secs|sec|s|minutes|minute|mins|min|m|heures|heure|h|jours|jour|j|d|semaines|semaine|sem|w)/gy;
const UNIT_SECS: Readonly<Record<string, number>> = {
  s: 1,
  sec: 1,
  secs: 1,
  seconde: 1,
  secondes: 1,
  m: 60,
  min: 60,
  mins: 60,
  minute: 60,
  minutes: 60,
  h: 3_600,
  heure: 3_600,
  heures: 3_600,
  d: 86_400,
  j: 86_400,
  jour: 86_400,
  jours: 86_400,
  w: 604_800,
  sem: 604_800,
  semaine: 604_800,
  semaines: 604_800,
};

export const NATIVE_COMMANDS: readonly NativeCommand[] = [
  { name: "help", usage: "/help [commande]", description: "Guide des commandes et des raccourcis", group: "info", sends: false },
  { name: "ping", usage: "/ping", description: "Latence de l'API, du gateway et de la voix", group: "info", sends: false },
  { name: "serverinfo", usage: "/serverinfo", description: "Fiche du serveur actuel", group: "info", sends: false },
  { name: "userinfo", usage: "/userinfo [@membre]", description: "Fiche d'un membre", group: "info", sends: false },
  { name: "diagnostics", usage: "/diagnostics", description: "Fiche technique du client, rapport anonymisé", group: "info", sends: false },
  { name: "clear", usage: "/clear", description: "Efface les messages d'Echo de ce salon", group: "info", sends: false },
  { name: "shrug", usage: "/shrug [texte]", description: "Ajoute ¯\\_(ツ)_/¯ à votre message", group: "chat", sends: true },
  { name: "tableflip", usage: "/tableflip [texte]", description: "Ajoute (╯°□°)╯︵ ┻━┻ à votre message", group: "chat", sends: true },
  { name: "unflip", usage: "/unflip [texte]", description: "Ajoute ┬─┬ノ( º _ ºノ) à votre message", group: "chat", sends: true },
  { name: "me", usage: "/me <action>", description: "Envoie une action en italique", group: "chat", sends: true },
  { name: "spoiler", usage: "/spoiler <texte>", description: "Envoie un texte masqué", group: "chat", sends: true },
  { name: "roll", usage: "/roll [NdM+K]", description: "Lance des dés (1 à 20 dés, 2 à 1000 faces)", group: "fun", sends: false },
  { name: "coinflip", usage: "/coinflip", description: "Pile ou face", group: "fun", sends: false },
  { name: "remind", usage: "/remind <durée> <note>", description: "Rappel personnel (15m, 2h, 1d)", group: "fun", sends: false },
  { name: "status", usage: "/status [texte]", description: "Change ou efface votre statut personnalisé", group: "fun", sends: false },
  { name: "afk", usage: "/afk [raison]", description: "Absent jusqu'à votre prochain message, Echo prévient qui vous mentionne", group: "info", sends: false },
  { name: "stats", usage: "/stats", description: "Votre activité des 7 derniers jours", group: "info", sends: false },
  { name: "poll", usage: '/poll "Question" "Choix A" "Choix B"', description: "Crée un sondage dans ce salon (2 à 10 choix)", group: "chat", sends: false },
  { name: "timer", usage: "/timer <durée> [libellé]", description: "Minuteur local de 5 s à 24 h (1h30, 5m, 90s)", group: "tools", sends: false },
  { name: "calc", usage: "/calc <expression>", description: "Calculatrice : + - * / ^ %, parenthèses, sqrt, abs, round", group: "tools", sends: false },
  { name: "convert", usage: "/convert <valeur> <source> <cible>", description: "Unités (km, lb, °C, Go, km/h…) et fuseaux horaires", group: "tools", sends: false },
  { name: "ask", usage: "/ask <question>", description: "Question à l'IA locale de l'instance", group: "ai", sends: false },
  { name: "recap", usage: "/recap [20|50]", description: "Résumé local des derniers messages de ce salon", group: "ai", sends: false },
];

export type OnboardingStep = {
  title: string;
  body: string;
  fields: EchoField[];
  action: EchoAction;
};

export const ONBOARDING_STEPS: readonly OnboardingStep[] = [
  {
    title: "Réglez votre micro et votre casque",
    body: "Choisissez vos périphériques, testez votre voix et le mode de détection dans **Voix & Vidéo** avant votre premier appel.",
    fields: [
      { label: "Micro", value: "Périphérique d'entrée et volume" },
      { label: "Casque", value: "Sortie audio et réduction du bruit" },
    ],
    action: { kind: "open-voice", label: "Ouvrir Voix & Vidéo" },
  },
  {
    title: "Choisissez votre thème",
    body: "Six thèmes, une couleur d'accent et le **Studio CSS** pour aller plus loin : tout se règle dans **Apparence**.",
    fields: [
      { label: "Thèmes", value: "Sombre, clair, Midnight Obsidian…" },
      { label: "Studio CSS", value: "Vos propres styles, en toute sécurité" },
    ],
    action: { kind: "open-appearance", label: "Ouvrir Apparence" },
  },
  {
    title: "Les raccourcis essentiels",
    body: "Trois gestes suffisent pour circuler partout dans rcord.",
    fields: [
      { label: "Ctrl+K", value: "Palette de navigation" },
      { label: "Ctrl+I", value: "Boîte de réception" },
      { label: "/help", value: "Toutes les commandes d'Echo" },
    ],
    action: { kind: "open-keybinds", label: "Voir les raccourcis clavier" },
  },
];

export function onboardingAfter(index: number, choice: "next" | "skip"): number | null {
  if (choice === "skip") {
    return null;
  }
  const next = index + 1;
  return next < ONBOARDING_STEPS.length ? next : null;
}

export const SHORTCUTS: readonly EchoField[] = [
  { label: "Ctrl+K", value: "Palette de commandes" },
  { label: "Ctrl+/", value: "Liste des raccourcis" },
  { label: "Échap", value: "Fermer le panneau ouvert" },
  { label: "Flèche haut", value: "Modifier votre dernier message" },
  { label: "Maj+Entrée", value: "Nouvelle ligne dans le message" },
];

export function nativeCommands(askEnabled: boolean): NativeCommand[] {
  return NATIVE_COMMANDS.filter((command) => askEnabled || command.group !== "ai");
}

export function isAiCommand(name: string): boolean {
  return NATIVE_COMMANDS.some((command) => command.name === name && command.group === "ai");
}

const QUOTES: Readonly<Record<string, string>> = { '"': '"', "“": "”", "«": "»", "„": "“" };

export function quotedArguments(args: string): { ok: true; parts: string[] } | { ok: false; error: string } {
  const parts: string[] = [];
  let index = 0;
  while (index < args.length) {
    const character = args[index];
    if (/\s/.test(character)) {
      index += 1;
      continue;
    }
    const closing = QUOTES[character];
    if (closing !== undefined) {
      const end = args.indexOf(closing, index + 1);
      if (end === -1) {
        return { ok: false, error: "Un guillemet n'est pas refermé." };
      }
      parts.push(args.slice(index + 1, end).replace(/\s+/g, " ").trim());
      index = end + 1;
      continue;
    }
    let end = index;
    while (end < args.length && !/\s/.test(args[end])) {
      end += 1;
    }
    parts.push(args.slice(index, end));
    index = end;
  }
  return { ok: true, parts };
}

export function parsePoll(args: string): { ok: true; question: string; answers: string[] } | { ok: false; error: string } {
  const usage = 'Usage : /poll "Question" "Choix A" "Choix B", chaque élément entre guillemets.';
  const split = quotedArguments(args.trim());
  if (!split.ok) {
    return { ok: false, error: `${split.error} ${usage}` };
  }
  const [question = "", ...answers] = split.parts;
  if (question === "" || answers.length === 0) {
    return { ok: false, error: usage };
  }
  if ([...question].length > POLL_QUESTION_MAX) {
    return { ok: false, error: `La question tient en ${POLL_QUESTION_MAX} caractères au plus.` };
  }
  if (answers.length < POLL_MIN_ANSWERS || answers.length > POLL_MAX_ANSWERS) {
    return { ok: false, error: `Un sondage propose de ${POLL_MIN_ANSWERS} à ${POLL_MAX_ANSWERS} choix (${answers.length} reçu${answers.length > 1 ? "s" : ""}).` };
  }
  if (answers.some((answer) => answer === "")) {
    return { ok: false, error: "Un choix est vide." };
  }
  if (answers.some((answer) => [...answer].length > POLL_ANSWER_MAX)) {
    return { ok: false, error: `Chaque choix tient en ${POLL_ANSWER_MAX} caractères au plus.` };
  }
  const folded = new Set(answers.map((answer) => answer.toLocaleLowerCase("fr")));
  if (folded.size !== answers.length) {
    return { ok: false, error: "Deux choix sont identiques." };
  }
  return { ok: true, question, answers };
}

export function parseTimerDuration(raw: string): number | null {
  const text = raw.trim().toLowerCase();
  if (/^\d{1,4}$/.test(text)) {
    return Number(text) * 60;
  }
  const clock = /^(\d{1,2}):(\d{2})(?::(\d{2}))?$/.exec(text);
  if (clock !== null) {
    const [, first, second, third] = clock;
    return third === undefined
      ? Number(first) * 60 + Number(second)
      : Number(first) * 3_600 + Number(second) * 60 + Number(third);
  }
  const hours = /^(\d{1,2})h(\d{1,2})$/.exec(text);
  if (hours !== null) {
    return Number(hours[1]) * 3_600 + Number(hours[2]) * 60;
  }
  const minutes = /^(\d{1,4})m(\d{1,2})$/.exec(text);
  if (minutes !== null) {
    return Number(minutes[1]) * 60 + Number(minutes[2]);
  }
  return parseDuration(text);
}

export function parseTimer(args: string): { ok: true; secs: number; label: string } | { ok: false; error: string } {
  const words = args.trim().split(/\s+/).filter((word) => word !== "");
  if (words.length === 0) {
    return { ok: false, error: "Usage : /timer <durée> [libellé], par exemple /timer 5m Pause café ou /timer 1h30." };
  }
  const secs = parseTimerDuration(words[0]);
  if (secs === null) {
    return { ok: false, error: "Durée illisible : utilisez par exemple 90s, 5m, 1h30 ou 25:00." };
  }
  if (secs < TIMER_MIN_SECS || secs > TIMER_MAX_SECS) {
    return { ok: false, error: "Un minuteur dure de 5 secondes à 24 heures." };
  }
  const label = words.slice(1).join(" ").slice(0, TIMER_LABEL_MAX);
  return { ok: true, secs, label: label === "" ? "Minuteur" : label };
}

export function timerClock(remainingMs: number): string {
  const total = Math.max(0, Math.ceil(remainingMs / 1000));
  const hours = Math.floor(total / 3_600);
  const minutes = Math.floor((total % 3_600) / 60);
  const seconds = total % 60;
  const pad = (value: number): string => String(value).padStart(2, "0");
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${pad(minutes)}:${pad(seconds)}`;
}

export function parseRecapCount(args: string): number | null {
  const text = args.trim();
  if (text === "") {
    return 20;
  }
  const value = Number(text);
  return RECAP_COUNTS.includes(value) ? value : null;
}

export function plainEcho(text: string): string {
  return text.replace(/[*`]/g, "").replace(/\s+/g, " ").trim();
}

export function afkNoticeDraft(name: string, reason: string, since: number, now: number): EchoDraft {
  const away = durationLabel(Math.max(0, now / 1000 - since));
  const cause = plainEcho(reason);
  return draft("info", `${plainEcho(name)} est absent`, cause === ""
    ? `**${plainEcho(name)}** est absent depuis ${away}.`
    : `**${plainEcho(name)}** est absent depuis ${away} : ${cause}`, {
    footer: "Votre message a bien été envoyé : il le lira à son retour.",
    command: "afk",
  });
}

export type StatsChannel = { channel_name: string; guild_name: string; messages: number };

export type StatsInput = { window_days: number; messages_sent: number; voice_secs: number; top_channels: StatsChannel[] };

export function statsDraft(stats: StatsInput): EchoDraft {
  const top = stats.top_channels.slice(0, 3);
  return draft("diagnostic", "Votre semaine sur rcord", `Activité des ${stats.window_days} derniers jours, calculée par votre instance.`, {
    command: "stats",
    fields: [
      { label: "Messages envoyés", value: String(stats.messages_sent) },
      { label: "Temps vocal", value: stats.voice_secs > 0 ? durationLabel(stats.voice_secs) : "aucun appel" },
      ...top.map((channel, index) => ({
        label: `Salon n° ${index + 1}`,
        value: `#${channel.channel_name} (${channel.guild_name}) : ${channel.messages} message${channel.messages > 1 ? "s" : ""}`,
      })),
    ],
    footer: top.length === 0 ? "Aucun salon de serveur cette semaine." : "Statistiques mises en cache une minute.",
  });
}

export function nativeSuggestions(
  content: string,
  askEnabled: boolean,
  shadowed: ReadonlySet<string> = new Set(),
): NativeCommand[] {
  const matched = NAME_PATTERN.exec(content);
  if (matched === null) {
    return [];
  }
  const typed = matched[1];
  return nativeCommands(askEnabled).filter(
    (command) => command.name.startsWith(typed) && !shadowed.has(command.name),
  );
}

export function parseEchoCommand(input: string, askEnabled: boolean): ParsedCommand | null {
  const matched = COMMAND_PATTERN.exec(input.trim());
  if (matched === null) {
    return null;
  }
  const name = matched[1].toLowerCase();
  if (!nativeCommands(askEnabled).some((command) => command.name === name)) {
    return null;
  }
  return { name, args: (matched[2] ?? "").trim() };
}

export function findNative(name: string, askEnabled: boolean): NativeCommand | null {
  const wanted = name.replace(/^\//, "").trim().toLowerCase();
  return nativeCommands(askEnabled).find((command) => command.name === wanted) ?? null;
}

export function escapeInline(text: string): string {
  return text.replace(MARKDOWN_SPECIALS, (found) => `\\${found}`);
}

export function chatText(name: string, args: string): { ok: true; content: string } | { ok: false; error: string } {
  const text = args.trim();
  switch (name) {
    case "shrug":
      return { ok: true, content: text === "" ? SHRUG : `${text} ${SHRUG}` };
    case "tableflip":
      return { ok: true, content: text === "" ? TABLEFLIP : `${text} ${TABLEFLIP}` };
    case "unflip":
      return { ok: true, content: text === "" ? UNFLIP : `${text} ${UNFLIP}` };
    case "me":
      return text === ""
        ? { ok: false, error: "Indiquez une action : /me <action>." }
        : { ok: true, content: `_${escapeInline(text.replace(/\s+/g, " "))}_` };
    case "spoiler":
      return text === ""
        ? { ok: false, error: "Indiquez le texte à masquer : /spoiler <texte>." }
        : { ok: true, content: `||${escapeInline(text)}||` };
    default:
      return { ok: false, error: `/${name} n'envoie pas de message.` };
  }
}

export function rollDice(
  spec: string,
  random: () => number,
): { ok: true; roll: DiceRoll } | { ok: false; error: string } {
  const raw = spec.trim() === "" ? "1d6" : spec.trim().replace(/\s+/g, "");
  const matched = DICE_PATTERN.exec(raw);
  if (matched === null) {
    return { ok: false, error: "Format attendu : NdM ou NdM+K, par exemple 1d6 ou 2d20+5." };
  }
  const count = matched[1] === undefined ? 1 : Number(matched[1]);
  const faces = Number(matched[2]);
  const modifier = matched[3] === undefined ? 0 : Number(matched[4]) * (matched[3] === "-" ? -1 : 1);
  if (count < 1 || count > DICE_MAX_COUNT) {
    return { ok: false, error: `Entre 1 et ${DICE_MAX_COUNT} dés par lancer.` };
  }
  if (faces < DICE_MIN_FACES || faces > DICE_MAX_FACES) {
    return { ok: false, error: `Un dé a entre ${DICE_MIN_FACES} et ${DICE_MAX_FACES} faces.` };
  }
  if (Math.abs(modifier) > DICE_MAX_MODIFIER) {
    return { ok: false, error: `Le modificateur est borné à ±${DICE_MAX_MODIFIER}.` };
  }
  const rolls = Array.from({ length: count }, () => {
    const value = Math.floor(random() * faces) + 1;
    return Math.min(Math.max(value, 1), faces);
  });
  const total = rolls.reduce((sum, value) => sum + value, 0) + modifier;
  return { ok: true, roll: { count, faces, modifier, rolls, total } };
}

export function rollLabel(roll: DiceRoll): string {
  const spec = `${roll.count}d${roll.faces}${roll.modifier === 0 ? "" : roll.modifier > 0 ? `+${roll.modifier}` : roll.modifier}`;
  const parts = roll.rolls.join(" + ");
  const modifier = roll.modifier === 0 ? "" : roll.modifier > 0 ? ` + ${roll.modifier}` : ` − ${-roll.modifier}`;
  return `${spec} : ${parts}${modifier} = ${roll.total}`;
}

export function coinFlip(random: () => number): "Pile" | "Face" {
  return random() < 0.5 ? "Pile" : "Face";
}

export function parseDuration(raw: string): number | null {
  const compact = raw.trim().toLowerCase();
  if (compact === "") {
    return null;
  }
  DURATION_PART.lastIndex = 0;
  let total = 0;
  let consumed = 0;
  for (;;) {
    while (compact[consumed] === " ") {
      consumed += 1;
    }
    if (consumed >= compact.length) {
      break;
    }
    DURATION_PART.lastIndex = consumed;
    const part = DURATION_PART.exec(compact);
    if (part === null) {
      return null;
    }
    total += Number(part[1]) * UNIT_SECS[part[2]];
    consumed = DURATION_PART.lastIndex;
  }
  return total > 0 ? total : null;
}

export function splitRemind(args: string): { ok: true; secs: number; note: string } | { ok: false; error: string } {
  const words = args.trim().split(/\s+/).filter((word) => word !== "");
  if (words.length === 0) {
    return { ok: false, error: "Usage : /remind <durée> <note>, par exemple /remind 15m appeler Paul." };
  }
  const secs = parseDuration(words[0]);
  if (secs === null) {
    return { ok: false, error: "Durée illisible : utilisez par exemple 15m, 2h, 1d ou 1h30m." };
  }
  if (secs < REMIND_MIN_SECS || secs > REMIND_MAX_SECS) {
    return { ok: false, error: "Un rappel se programme entre 1 minute et 365 jours." };
  }
  const note = words.slice(1).join(" ");
  if (note === "") {
    return { ok: false, error: "Ajoutez une note après la durée : /remind 15m appeler Paul." };
  }
  return { ok: true, secs, note: note.slice(0, 256) };
}

export function durationLabel(totalSecs: number): string {
  const secs = Math.max(0, Math.round(totalSecs));
  const days = Math.floor(secs / 86_400);
  const hours = Math.floor((secs % 86_400) / 3_600);
  const minutes = Math.floor((secs % 3_600) / 60);
  const seconds = secs % 60;
  if (days > 0) {
    return hours > 0 ? `${days} j ${hours} h` : `${days} j`;
  }
  if (hours > 0) {
    return minutes > 0 ? `${hours} h ${minutes} min` : `${hours} h`;
  }
  if (minutes > 0) {
    return seconds > 0 ? `${minutes} min ${seconds} s` : `${minutes} min`;
  }
  return `${seconds} s`;
}

export function latencyLabel(ms: number | null): string {
  return ms === null || !Number.isFinite(ms) ? "indisponible" : `${Math.max(0, Math.round(ms))} ms`;
}

export function bytesLabel(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} Gio`;
  }
  if (bytes >= 1024 * 1024) {
    return `${Math.round(bytes / (1024 * 1024))} Mio`;
  }
  return `${Math.max(1, Math.round(bytes / 1024))} Kio`;
}

export function securityLevel(signals: SecuritySignals): string {
  if (signals.administrator || signals.manages) {
    return "Faible : @everyone dispose de droits de gestion";
  }
  if (signals.mentionsEveryone) {
    return "Modéré : @everyone peut notifier tout le serveur";
  }
  return "Élevé : @everyone n'a aucun droit sensible";
}

function maskIpv6(found: string): string {
  const colons = found.split(":").length - 1;
  return found.includes("::") || colons >= 4 ? "[IP masquée]" : found;
}

export function anonymizeReport(text: string): string {
  return text
    .replace(/\b(cookie|set-cookie)\s*[:=][^\n]*/gi, "$1: [cookies masqués]")
    .replace(/\b(bearer|bot|token|authorization)(\s*[:=]?\s+|\s*[:=]\s*)[^\s,;]+/gi, "$1$2[jeton masqué]")
    .replace(/\beyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}/g, "[jeton masqué]")
    .replace(/[A-Z0-9._%+-]+@[A-Z0-9-]+(?:\.[A-Z0-9-]+)*\.[A-Z]{2,}/gi, "[email masqué]")
    .replace(/\b(https?|wss?):\/\/[^\s/]+/gi, "$1://[hôte masqué]")
    .replace(/\b([A-Za-z_][A-Za-z0-9_-]{1,40})=([^;\s&]{6,})/g, "$1=[masqué]")
    .replace(/\b[A-Za-z0-9+/_-]{24,}={0,2}/g, "[jeton masqué]")
    .replace(/\b(?:\d{1,3}\.){3}\d{1,3}\b/g, "[IP masquée]")
    .replace(/(?:[0-9a-f]{1,4}:){1,7}:?(?:[0-9a-f]{1,4})?|::(?:[0-9a-f]{1,4})?/gi, maskIpv6)
    .replace(/\b\d{15,20}\b/g, "[id masqué]");
}

export function diagnosticsFields(input: DiagnosticsInput): EchoField[] {
  return [
    { label: "Client rcord", value: input.clientVersion },
    {
      label: "Serveur",
      value:
        input.serverVersion === null
          ? "injoignable"
          : `${input.serverVersion}${input.serverUptimeSecs === null ? "" : `, en ligne depuis ${durationLabel(input.serverUptimeSecs)}`}`,
    },
    { label: "Environnement", value: input.desktop ? "Application de bureau Windows (WebView2)" : "Navigateur" },
    { label: "Navigateur", value: input.userAgent },
    { label: "Connexion", value: `${input.online ? "en ligne" : "hors ligne"}, gateway ${input.gatewayStatus}` },
    {
      label: "Transport vocal",
      value: input.voiceTransport === null ? "aucun appel en cours" : `${input.voiceTransport}${input.voiceMode === null ? "" : ` (${input.voiceMode})`}`,
    },
    { label: "Micro", value: input.microphone },
    { label: "Sortie audio", value: input.speakers },
    { label: "Politique de sécurité (CSP)", value: input.csp },
    { label: "Langue et écran", value: `${input.language}, ${input.screen}` },
  ];
}

export function diagnosticsReport(input: DiagnosticsInput): string {
  const lines = diagnosticsFields(input).map((field) => `${field.label} : ${field.value}`);
  return anonymizeReport(["Rapport de diagnostic rcord", ...lines].join("\n"));
}

export function echoSegments(text: string): EchoSegment[] {
  const segments: EchoSegment[] = [];
  const pattern = /\*\*([^*\n]+)\*\*|`([^`\n]+)`/g;
  let last = 0;
  for (const found of text.matchAll(pattern)) {
    const at = found.index ?? 0;
    if (at > last) {
      segments.push({ kind: "text", text: text.slice(last, at) });
    }
    if (found[1] !== undefined) {
      segments.push({ kind: "bold", text: found[1] });
    } else {
      segments.push({ kind: "code", text: found[2] ?? "" });
    }
    last = at + found[0].length;
  }
  if (last < text.length) {
    segments.push({ kind: "text", text: text.slice(last) });
  }
  return segments;
}

export function appendCapped<T>(list: readonly T[], item: T, cap: number = ECHO_LIMIT): T[] {
  const next = [...list, item];
  return next.length > cap ? next.slice(next.length - cap) : next;
}

export function draft(tone: EchoTone, title: string, body: string, extra: Partial<EchoDraft> = {}): EchoDraft {
  return {
    tone,
    title,
    body,
    fields: [],
    footer: null,
    action: null,
    until: null,
    report: null,
    command: null,
    ...extra,
  };
}

function timeoutUntil(message: string): number | null {
  const matched = /until (\d{9,12})/.exec(message);
  return matched === null ? null : Number(matched[1]) * 1000;
}

function automodRule(message: string): string | null {
  return /"([^"]+)"/.exec(message)?.[1] ?? null;
}

export function failureCard(failure: FailureInput): EchoDraft {
  const { status, code, message, retryAfter, place, now } = failure;
  if (code === 40055) {
    return draft("security", "Fil officiel en lecture seule", "Le compte officiel **rcord** n'accepte pas de réponse : ce fil ne sert qu'aux alertes et aux annonces de l'instance.", {
      footer: "Pour toute question, contactez un administrateur de l'instance.",
    });
  }
  if (code === 40054) {
    return draft("security", "Compte officiel protégé", "Le compte **rcord** ne peut être ni ajouté en ami, ni bloqué, ni invité, ni appelé.");
  }
  if (status === 429 && retryAfter !== null && (code === 40031 || code === null)) {
    return draft("warning", "Mode lent actif", "Ce salon limite la cadence des messages. Vous pourrez écrire à nouveau à la fin du compte à rebours.", {
      until: now + retryAfter * 1000,
    });
  }
  if (status === 429) {
    return draft("warning", "Doucement !", "Vous envoyez des messages trop vite. Patientez quelques secondes avant de réessayer.", {
      until: retryAfter === null ? null : now + retryAfter * 1000,
    });
  }
  if (code === 40034) {
    const rule = automodRule(message);
    return draft("warning", "Message bloqué par AutoMod", rule === null
      ? "La modération automatique de ce serveur a refusé votre message."
      : `La règle **${rule}** de la modération automatique a refusé votre message.`, {
      footer: "Reformulez votre message ou contactez un modérateur.",
    });
  }
  if (code === 40035) {
    const until = timeoutUntil(message);
    return draft("warning", "Exclusion temporaire active", "Un modérateur vous a exclu temporairement : vous ne pouvez ni écrire, ni réagir, ni rejoindre la voix.", {
      until,
      footer: until === null ? null : `Fin de l'exclusion : ${new Date(until).toLocaleString("fr-FR")}.`,
    });
  }
  if (status === 413) {
    const limit = failure.maxFileBytes;
    return draft("warning", "Pièce jointe trop lourde", limit === null
      ? "Ce fichier dépasse la taille autorisée par l'instance."
      : `Ce fichier dépasse la taille autorisée par l'instance (**${bytesLabel(limit)}** au plus).`, {
      footer: "Compressez le fichier ou partagez un lien.",
    });
  }
  if (status === 403 && place === "dm") {
    const peer = failure.peerName ?? "Cette personne";
    if (failure.blockedByMe) {
      return draft("info", "Vous avez bloqué cette personne", `Débloquez **${peer}** pour lui écrire à nouveau.`, {
        action: { kind: "open-blocked", label: "Voir les personnes bloquées" },
      });
    }
    return draft("info", "Message privé impossible", `**${peer}** n'accepte pas vos messages privés pour le moment : ses réglages de confidentialité ou un blocage l'empêchent.`, {
      action: { kind: "open-privacy", label: "Ouvrir Confidentialité" },
    });
  }
  if (status === 403) {
    return draft("warning", "Permission manquante", "Il vous manque une permission dans ce salon (écrire, joindre des fichiers ou réagir).", {
      footer: "Demandez à un administrateur du serveur de vérifier vos rôles.",
    });
  }
  if (status >= 500) {
    return draft("warning", "Le serveur n'a pas pu traiter la demande", `Erreur ${status} : réessayez dans un instant.`);
  }
  return draft("warning", "Action refusée", message === "" ? `Le serveur a répondu ${status}.` : message);
}

export function helpDraft(topic: string, askEnabled: boolean, botCommands: readonly { name: string; description: string; origin: string }[]): EchoDraft {
  const wanted = topic.trim();
  if (wanted !== "") {
    const native = findNative(wanted, askEnabled);
    if (native !== null) {
      return draft("info", `Aide : /${native.name}`, native.description, {
        fields: [{ label: "Utilisation", value: native.usage }],
        command: "help",
      });
    }
    const bot = botCommands.find((command) => command.name === wanted.replace(/^\//, "").toLowerCase());
    if (bot !== undefined) {
      return draft("info", `Aide : /${bot.name}`, bot.description, {
        fields: [{ label: "Fournie par", value: bot.origin }],
        command: "help",
      });
    }
    return draft("warning", "Commande inconnue", `Aucune commande ne s'appelle **${wanted}**. Tapez /help pour la liste complète.`, {
      command: "help",
    });
  }
  const fields: EchoField[] = nativeCommands(askEnabled).map((command) => ({
    label: command.usage,
    value: command.description,
  }));
  for (const command of botCommands) {
    fields.push({ label: `/${command.name}`, value: `${command.description} (${command.origin})` });
  }
  for (const shortcut of SHORTCUTS) {
    fields.push({ label: shortcut.label, value: shortcut.value });
  }
  return draft("info", "Commandes d'Echo", "Voici les commandes disponibles ici, celles des robots du serveur et les raccourcis principaux. Les horodatages <t:UNIX:R> s'affichent dans le fuseau de chacun.", {
    fields,
    footer: "Les réponses d'Echo ne sont visibles que par vous et ne sont jamais enregistrées.",
    command: "help",
  });
}

export function snowflakeDate(id: string, epochMs: number): Date | null {
  try {
    return new Date(Number(BigInt(id) >> 22n) + epochMs);
  } catch {
    return null;
  }
}
