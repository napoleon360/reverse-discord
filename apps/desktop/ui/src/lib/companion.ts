export type EchoTone = "info" | "warning" | "security" | "diagnostic" | "success";

export type EchoActionKind = "open-privacy" | "open-sessions" | "open-blocked" | "copy-report" | "open-voice" | "open-appearance" | "open-keybinds";

export type EchoAction = { kind: EchoActionKind; label: string };

export type EchoField = { label: string; value: string; group?: string };

export type EchoButtonKind =
  | "copy"
  | "share"
  | "rerun"
  | "help"
  | "timer-pause"
  | "timer-resume"
  | "timer-stop"
  | "timer-extend"
  | "jump"
  | "ai-recap"
  | "cancel"
  | "open-saved"
  | "afk-off";

export type EchoButton = { kind: EchoButtonKind; label: string; payload: string; primary?: boolean };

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
  buttons: EchoButton[];
};

export type EchoMessage = EchoDraft & { id: string; createdAt: number };

export type NativeGroup = "info" | "chat" | "fun" | "tools" | "time" | "ai";

export type NativeCommand = {
  name: string;
  usage: string;
  description: string;
  group: NativeGroup;
  sends: boolean;
  aliases?: readonly string[];
  examples?: readonly string[];
  secret?: boolean;
};

export type ParsedCommand = { name: string; args: string };

export type EchoSegment = { kind: "text" | "bold" | "code" | "stamp"; text: string };

export type StampFormatter = (seconds: number, style: string) => string;

export type DiceRoll = { count: number; faces: number; modifier: number; rolls: number[]; total: number };

export type DiceTerm = { sign: 1 | -1; count: number; faces: number; keep: "high" | "low" | null; keepCount: number; rolls: number[]; kept: boolean[]; subtotal: number };

export type FormulaRoll = { spec: string; mode: "normal" | "advantage" | "disadvantage"; terms: DiceTerm[]; modifier: number; total: number };

export type CoinFlips = { flips: ("Pile" | "Face")[]; pile: number; face: number };

export type FailureInput = {
  status: number;
  code: number | null;
  message: string;
  retryAfter: number | null;
  place: "channel" | "dm" | "call";
  blockedByMe: boolean;
  peerName: string | null;
  maxFileBytes: number | null;
  now: number;
  locale?: string;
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
export const DICE_MAX_TERMS = 8;
export const DICE_MAX_TOTAL = 60;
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
export const AFK_MIN_SECS = 60;
export const AFK_MAX_SECS = 7 * 86_400;
export const NOTE_MAX_CHARS = 1800;
export const PICK_MAX_CHOICES = 25;
export const TEAM_MAX = 10;
export const COIN_MAX = 100;
export const PASSWORD_MIN = 8;
export const PASSWORD_MAX = 128;
export const RECAP_COUNTS: readonly number[] = [20, 50, 100];
export const SHRUG = String.raw`¯\\\_(ツ)\_/¯`;
export const TABLEFLIP = "(╯°□°)╯︵ ┻━┻";
export const UNFLIP = "┬─┬ノ( º _ ºノ)";

export const GROUP_LABELS: Readonly<Record<NativeGroup, string>> = {
  info: "Infos et compte",
  chat: "Messages",
  fun: "Hasard et jeux",
  tools: "Outils",
  time: "Temps et rappels",
  ai: "IA locale",
};

const GROUP_WORDS: Readonly<Record<string, NativeGroup>> = {
  info: "info",
  infos: "info",
  compte: "info",
  chat: "chat",
  messages: "chat",
  message: "chat",
  fun: "fun",
  hasard: "fun",
  jeux: "fun",
  jeu: "fun",
  outils: "tools",
  outil: "tools",
  tools: "tools",
  temps: "time",
  time: "time",
  rappels: "time",
  minuteurs: "time",
  ia: "ai",
  ai: "ai",
};

const MARKDOWN_SPECIALS = /[\\*_~|`]/g;
const NAME_PATTERN = /^\/([a-z]{0,32})$/;
const NAMESPACE_PATTERN = /^\/echo\s+([a-z]{0,32})$/;
const COMMAND_PATTERN = /^\/([a-z]{1,32})(?:\s+([\s\S]*))?$/;
const SUBCOMMAND_PATTERN = /^([a-z]{1,32})(?:\s+([\s\S]*))?$/i;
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
  { name: "help", usage: "/help [commande]", description: "Guide des commandes et des raccourcis", group: "info", sends: false, aliases: ["aide"], examples: ["/help outils", "/help roll"] },
  { name: "echo", usage: "/echo <commande> [arguments]", description: "Appelle Echo même si un robot du serveur prend le même nom court", group: "info", sends: false, examples: ["/echo roll 2d20+5", "/echo help temps"] },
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
  { name: "roll", usage: "/roll [NdM+K]", description: "Dés : 2d20+5, 4d6kh3, 1d20 avantage ou désavantage, d%", group: "fun", sends: false, aliases: ["dice", "des"], examples: ["/roll 2d20+5", "/roll 1d20 avantage", "/roll 4d6kh3", "/roll 2d6+1d4-1"] },
  { name: "coinflip", usage: "/coinflip [nombre]", description: "Pile ou face, jusqu'à 100 lancers", group: "fun", sends: false, aliases: ["coin", "pile"], examples: ["/coin", "/coin 10"] },
  { name: "pick", usage: "/pick <choix A, choix B, …>", description: "Tire un choix au hasard (virgules, | ou guillemets)", group: "fun", sends: false, aliases: ["choose", "choix"], examples: ["/pick pizza, sushi, burger", '/pick "Le film" "La série"'] },
  { name: "team", usage: "/team [nombre] [noms…]", description: "Équipes au hasard avec le salon vocal actuel ou une liste", group: "fun", sends: false, aliases: ["teams", "equipes"], examples: ["/team 2", "/team 3 Alice, Bob, Carol, Dan, Eve, Fred"] },
  { name: "oracle", usage: "/oracle <question>", description: "La boule magique répond à votre question", group: "fun", sends: false, aliases: ["boule"] },
  { name: "remind", usage: "/remind <quand> <note>", description: "Rappel : dans 20m, demain 9h, lundi 14h30, le 12/12 18h", group: "time", sends: false, aliases: ["rappel"], examples: ["/remind dans 20m sortir le linge", "/remind demain 9h appeler Paul", "/remind lundi 14h30 réunion"], secret: false },
  { name: "recap", usage: "/recap [20|50|100|non-lus]", description: "Résumé local : participants, liens, questions, épinglés, réactions", group: "chat", sends: false, aliases: ["resume"], examples: ["/recap", "/recap non-lus", "/recap 100"], secret: false },
  { name: "status", usage: "/status [texte] [durée]", description: "Statut personnalisé ou présence (en ligne, absent, occupé, invisible)", group: "info", sends: false, aliases: ["statut"], examples: ["/status En réunion 1h", "/status occupé", "/status off"] },
  { name: "afk", usage: "/afk [durée] [raison]", description: "Absent jusqu'à votre prochain message, avec résumé des mentions au retour", group: "info", sends: false, aliases: ["absent"], examples: ["/afk 30m déjeuner", "/afk réunion", "/afk off"] },
  { name: "stats", usage: "/stats [moi|salon|serveur]", description: "Votre semaine, l'activité du salon ou du serveur", group: "info", sends: false, examples: ["/stats", "/stats salon", "/stats serveur"] },
  { name: "poll", usage: '/poll "Question" "Choix A" "Choix B"', description: "Sondage en une ligne : guillemets, ou Question ? A, B, C", group: "chat", sends: false, aliases: ["sondage"], examples: ['/poll "On sort quand ?" "Vendredi" "Samedi"', "/poll Pizza ou sushi ? Pizza, Sushi"], secret: false },
  { name: "note", usage: "/note <texte>", description: "Range une note dans Messages enregistrés sans quitter le salon", group: "chat", sends: false, aliases: ["memo"], examples: ["/note acheter du pain"], secret: false },
  { name: "timer", usage: "/timer <durée> [libellé]", description: "Minuteurs nommés de 5 s à 24 h : pause, reprise, arrêt, +5 min", group: "time", sends: false, aliases: ["minuteur"], examples: ["/timer 5m Pâtes", "/timer list", "/timer pause Pâtes", "/timer stop"] },
  { name: "pomodoro", usage: "/pomodoro [travail] [pause] [cycles]", description: "Cycles 25/5 avec statut « Concentration » qui expire seul", group: "time", sends: false, aliases: ["pomo"], examples: ["/pomodoro", "/pomodoro 50 10 2", "/pomodoro stop"] },
  { name: "time", usage: "/time [heure] [fuseaux…]", description: "Horloge mondiale et horodatages à partager", group: "time", sends: false, aliases: ["heure"], examples: ["/time Tokyo New_York", "/time 18:30", "/time demain 9h"] },
  { name: "calc", usage: "/calc <expression>", description: "Calculatrice : + - * / ^ % !, parenthèses, sqrt, sin, log, min, max…", group: "tools", sends: false, aliases: ["math"], examples: ["/calc (2 + 3) * 4^2", "/calc 15% * 80", "/calc max(3, 7) + 5!"] },
  { name: "convert", usage: "/convert <valeur> <source> <cible>", description: "Unités, devises (taux fixes et vos taux) et fuseaux horaires", group: "tools", sends: false, aliases: ["conv"], examples: ["/convert 12 km mi", "/convert 90 min h", "/convert 100 eur xof", "/convert 18:30 Paris Tokyo"] },
  { name: "rate", usage: "/rate <de> <vers> <taux>", description: "Enregistre sur cet appareil un taux de change pour /convert", group: "tools", sends: false, aliases: ["taux"], examples: ["/rate EUR USD 1,08", "/rate list", "/rate clear"] },
  { name: "password", usage: "/password [longueur] [simple]", description: "Mot de passe aléatoire généré localement", group: "tools", sends: false, aliases: ["mdp"], examples: ["/password", "/password 32 simple"] },
  { name: "ask", usage: "/ask <question>", description: "Question à l'IA locale de l'instance", group: "ai", sends: false, secret: false },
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

export const ORACLE_ANSWERS: readonly string[] = [
  "C'est certain.",
  "Sans aucun doute.",
  "Oui, absolument.",
  "Très probablement.",
  "Les signes disent oui.",
  "C'est bien parti.",
  "Réponse floue, réessayez.",
  "Demandez plus tard.",
  "Mieux vaut ne pas vous le dire maintenant.",
  "Concentrez-vous et redemandez.",
  "N'y comptez pas.",
  "Ma réponse est non.",
  "Mes sources disent non.",
  "C'est peu probable.",
  "J'en doute fort.",
];

export function nativeCommands(askEnabled: boolean): NativeCommand[] {
  return NATIVE_COMMANDS.filter((command) => askEnabled || command.group !== "ai");
}

export function isAiCommand(name: string): boolean {
  return NATIVE_COMMANDS.some((command) => command.name === name && command.group === "ai");
}

function resolveNative(name: string, askEnabled: boolean): NativeCommand | null {
  const wanted = name.toLowerCase();
  return (
    nativeCommands(askEnabled).find(
      (command) => command.name === wanted || (command.aliases ?? []).includes(wanted),
    ) ?? null
  );
}

export function allowedInSecret(name: string): boolean {
  return NATIVE_COMMANDS.find((command) => command.name === name)?.secret !== false;
}

export function normalizeCommand(input: string): string {
  return input.trim().replace(/^\/([A-Za-z]{1,32})(?=\s|$)/, (_, name: string) => `/${name.toLowerCase()}`);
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

function inlinePoll(args: string): { question: string; answers: string[] } | null {
  const mark = args.indexOf("?");
  if (mark <= 0 || /^["“«„]/.test(args.trim())) {
    return null;
  }
  const question = args.slice(0, mark + 1).replace(/\s+/g, " ").trim();
  const answers = args
    .slice(mark + 1)
    .split(/[,;|]/)
    .map((answer) => answer.replace(/\s+/g, " ").trim())
    .filter((answer) => answer !== "");
  return { question, answers };
}

export function parsePoll(args: string): { ok: true; question: string; answers: string[] } | { ok: false; error: string } {
  const usage = 'Usage : /poll "Question" "Choix A" "Choix B", ou /poll Question ? Choix A, Choix B.';
  const inline = inlinePoll(args);
  let question = "";
  let answers: string[] = [];
  if (inline !== null) {
    question = inline.question;
    answers = inline.answers;
  } else {
    const split = quotedArguments(args.trim());
    if (!split.ok) {
      return { ok: false, error: `${split.error} ${usage}` };
    }
    [question = "", ...answers] = split.parts;
  }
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
  const label = clipChars(words.slice(1).join(" "), TIMER_LABEL_MAX);
  return { ok: true, secs, label: label === "" ? "Minuteur" : label };
}

export type TimerVerb = { verb: "start" | "list" | "pause" | "resume" | "stop" | "extend"; target: string; secs: number };

export function timerVerb(args: string): TimerVerb {
  const words = args.trim().split(/\s+/).filter((word) => word !== "");
  const first = (words[0] ?? "").toLowerCase();
  const rest = words.slice(1).join(" ");
  if (first === "list" || first === "liste" || first === "ls") {
    return { verb: "list", target: rest, secs: 0 };
  }
  if (first === "pause") {
    return { verb: "pause", target: rest, secs: 0 };
  }
  if (first === "resume" || first === "reprendre" || first === "reprise") {
    return { verb: "resume", target: rest, secs: 0 };
  }
  if (first === "stop" || first === "cancel" || first === "annuler" || first === "arreter" || first === "arrêter") {
    return { verb: "stop", target: rest, secs: 0 };
  }
  if (first === "add" || first === "plus" || first === "prolonger" || /^\+/.test(first)) {
    const amount = /^\+/.test(first) ? first.slice(1) : (words[1] ?? "");
    const target = /^\+/.test(first) ? rest : words.slice(2).join(" ");
    return { verb: "extend", target, secs: parseTimerDuration(amount === "" ? "5" : amount) ?? 0 };
  }
  return { verb: "start", target: args.trim(), secs: 0 };
}

export function timerClock(remainingMs: number): string {
  const total = Math.max(0, Math.ceil(remainingMs / 1000));
  const hours = Math.floor(total / 3_600);
  const minutes = Math.floor((total % 3_600) / 60);
  const seconds = total % 60;
  const pad = (value: number): string => String(value).padStart(2, "0");
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${pad(minutes)}:${pad(seconds)}`;
}

export type PomodoroPlan = { focusSecs: number; breakSecs: number; longSecs: number; rounds: number };

export function parsePomodoro(args: string): { ok: true; plan: PomodoroPlan } | { ok: false; error: string } | { ok: true; stop: true } {
  const words = args.trim().toLowerCase().split(/\s+/).filter((word) => word !== "");
  if (words[0] === "stop" || words[0] === "off" || words[0] === "arreter" || words[0] === "arrêter") {
    return { ok: true, stop: true };
  }
  const numbers = words.map((word) => (/^\d{1,3}$/.test(word) ? Number(word) : Number.NaN));
  if (numbers.some((value) => Number.isNaN(value))) {
    return { ok: false, error: "Usage : /pomodoro [minutes de travail] [minutes de pause] [cycles], par exemple /pomodoro 25 5 4." };
  }
  const [focus = 25, pause = 5, rounds = 4] = numbers;
  if (focus < 1 || focus > 180 || pause < 1 || pause > 60 || rounds < 1 || rounds > 12) {
    return { ok: false, error: "Travail de 1 à 180 min, pause de 1 à 60 min, de 1 à 12 cycles." };
  }
  return { ok: true, plan: { focusSecs: focus * 60, breakSecs: pause * 60, longSecs: Math.min(pause * 3, 60) * 60, rounds } };
}

export function parseRecapCount(args: string): number | null {
  const text = args.trim();
  if (text === "") {
    return 20;
  }
  const value = Number(text);
  return RECAP_COUNTS.includes(value) ? value : null;
}

export function parseRecapScope(args: string): { kind: "latest"; count: number } | { kind: "unread" } | { kind: "ai"; count: number } | null {
  const words = args.trim().toLowerCase().split(/\s+/).filter((word) => word !== "");
  if (words[0] === "non-lus" || words[0] === "nonlus" || words[0] === "unread" || words[0] === "nouveaux") {
    return words.length === 1 ? { kind: "unread" } : null;
  }
  if (words[0] === "ia" || words[0] === "ai") {
    const count = parseRecapCount(words.slice(1).join(" "));
    return count === null || count > 50 ? null : { kind: "ai", count };
  }
  const count = parseRecapCount(words.join(" "));
  return count === null ? null : { kind: "latest", count };
}

export function plainEcho(text: string): string {
  return text.replace(/[*`]/g, "").replace(/\s+/g, " ").trim();
}

export function clipChars(text: string, max: number): string {
  const characters = [...text];
  return characters.length <= max ? text : characters.slice(0, max).join("");
}

export function afkNoticeDraft(name: string, reason: string, since: number, now: number, until: number | null = null, locale = "fr-FR"): EchoDraft {
  const away = durationLabel(Math.max(0, now / 1000 - since));
  const cause = plainEcho(reason);
  const at = until === null ? "" : new Date(until * 1000).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
  const back = until === null ? "" : until * 1000 > now ? ` De retour prévu vers ${at}.` : ` Retour prévu vers ${at}, déjà dépassé.`;
  return draft("info", `${plainEcho(name)} est absent`, cause === ""
    ? `**${plainEcho(name)}** est absent depuis ${away}.${back}`
    : `**${plainEcho(name)}** est absent depuis ${away} : ${cause}${back === "" ? "" : `.${back}`}`, {
    footer: "Votre message a bien été envoyé : il le lira à son retour.",
    command: "afk",
  });
}

export function durationAt(words: readonly string[], index: number): { secs: number; used: number } | null {
  const first = words[index] ?? "";
  const second = words[index + 1] ?? "";
  if (/^\d{1,6}$/.test(first) && second !== "") {
    const joined = parseDuration(`${first} ${second}`.toLowerCase());
    if (joined !== null) {
      return { secs: joined, used: 2 };
    }
  }
  if (/\d/.test(first) && /[a-z:]/i.test(first)) {
    const single = parseTimerDuration(first);
    if (single !== null) {
      return { secs: single, used: 1 };
    }
  }
  return null;
}

export type AfkArgs = { kind: "off" } | { kind: "set"; reason: string; durationSecs: number | null };

export function parseAfk(args: string): { ok: true; afk: AfkArgs } | { ok: false; error: string } {
  const text = args.trim().replace(/\s+/g, " ");
  const lowered = text.toLowerCase();
  if (lowered === "off" || lowered === "fin" || lowered === "retour" || lowered === "stop") {
    return { ok: true, afk: { kind: "off" } };
  }
  const words = text.split(" ").filter((word) => word !== "");
  let durationSecs: number | null = null;
  let reasonWords = words;
  const head = (words[0] ?? "").toLowerCase();
  const pour = head === "pour" || head === "pendant";
  const found = durationAt(words, pour ? 1 : 0);
  if (found !== null) {
    durationSecs = found.secs;
    reasonWords = words.slice((pour ? 1 : 0) + found.used);
  }
  if (durationSecs !== null && (durationSecs < AFK_MIN_SECS || durationSecs > AFK_MAX_SECS)) {
    return { ok: false, error: "Une absence estimée dure de 1 minute à 7 jours." };
  }
  const reason = reasonWords.join(" ");
  if ([...reason].length > AFK_REASON_MAX) {
    return { ok: false, error: `La raison tient en ${AFK_REASON_MAX} caractères au plus.` };
  }
  return { ok: true, afk: { kind: "set", reason, durationSecs } };
}

export type StatusArgs =
  | { kind: "show" }
  | { kind: "clear" }
  | { kind: "presence"; status: "online" | "idle" | "dnd" | "offline"; label: string }
  | { kind: "custom"; text: string; durationSecs: number | null };

const PRESENCE_WORDS: ReadonlyArray<readonly [string, "online" | "idle" | "dnd" | "offline", string]> = [
  ["en ligne", "online", "En ligne"],
  ["online", "online", "En ligne"],
  ["absent", "idle", "Absent"],
  ["idle", "idle", "Absent"],
  ["occupé", "dnd", "Ne pas déranger"],
  ["occupe", "dnd", "Ne pas déranger"],
  ["ne pas déranger", "dnd", "Ne pas déranger"],
  ["ne pas deranger", "dnd", "Ne pas déranger"],
  ["dnd", "dnd", "Ne pas déranger"],
  ["invisible", "offline", "Invisible"],
];

export function parseStatus(args: string): { ok: true; status: StatusArgs } | { ok: false; error: string } {
  const text = args.trim().replace(/\s+/g, " ");
  const lowered = text.toLowerCase();
  if (text === "") {
    return { ok: true, status: { kind: "show" } };
  }
  if (lowered === "off" || lowered === "clear" || lowered === "efface" || lowered === "effacer" || lowered === "aucun") {
    return { ok: true, status: { kind: "clear" } };
  }
  const presence = PRESENCE_WORDS.find(([word]) => word === lowered);
  if (presence !== undefined) {
    return { ok: true, status: { kind: "presence", status: presence[1], label: presence[2] } };
  }
  const words = text.split(" ");
  let durationSecs: number | null = null;
  let kept = words;
  const pair = words.length > 2 ? durationAt(words, words.length - 2) : null;
  const single = durationAt(words, words.length - 1);
  const found = pair !== null && pair.used === 2 ? pair : single;
  if (found !== null && words.length > found.used) {
    durationSecs = found.secs;
    const cut = words.length - found.used;
    const before = (words[cut - 1] ?? "").toLowerCase();
    kept = words.slice(0, before === "pendant" || before === "pour" ? cut - 1 : cut);
  }
  const custom = kept.join(" ");
  if (custom === "") {
    return { ok: false, error: "Indiquez le texte du statut avant sa durée : /status En réunion 1h." };
  }
  if ([...custom].length > 128) {
    return { ok: false, error: "Un statut tient en 128 caractères au plus." };
  }
  if (durationSecs !== null && (durationSecs < 60 || durationSecs > 7 * 86_400)) {
    return { ok: false, error: "Un statut temporaire dure de 1 minute à 7 jours." };
  }
  return { ok: true, status: { kind: "custom", text: custom, durationSecs } };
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

export type StatsAuthor = { user_id: string; name: string; messages: number };

export type ChannelStatsInput = {
  window_days: number;
  messages: number;
  messages_week: number;
  authors: number;
  mine: number;
  pinned: number;
  first_message_at?: number;
  top_authors: StatsAuthor[];
  hours_utc: number[];
};

export type GuildStatsInput = {
  window_days: number;
  members: number;
  new_members_week: number;
  joined_at?: number;
  visible_channels: number;
  messages: number;
  messages_week: number;
  authors: number;
  mine: number;
  top_channels: { channel_name: string; messages: number }[];
  top_authors: StatsAuthor[];
  hours_utc: number[];
};

export function busiestHour(hoursUtc: readonly number[], offsetMinutes: number): number | null {
  if (hoursUtc.length !== 24 || hoursUtc.every((count) => count <= 0)) {
    return null;
  }
  const shift = Math.floor(offsetMinutes / 60);
  const local = Array.from({ length: 24 }, (_, hour) => hoursUtc[(((hour - shift) % 24) + 24) % 24] ?? 0);
  let best = 0;
  for (let hour = 1; hour < 24; hour += 1) {
    if (local[hour] > local[best]) {
      best = hour;
    }
  }
  return best;
}

function plural(count: number, word: string): string {
  return `${count} ${word}${Math.abs(count) > 1 ? "s" : ""}`;
}

function share(part: number, whole: number): string {
  return whole <= 0 ? "0 %" : `${Math.round((part / whole) * 100)} %`;
}

function authorLines(authors: readonly StatsAuthor[], total: number): string {
  return authors.length === 0 ? "personne" : authors.map((author) => `${plainEcho(author.name)} (${author.messages}, ${share(author.messages, total)})`).join(", ");
}

export function channelStatsDraft(name: string, stats: ChannelStatsInput, offsetMinutes: number, locale = "fr-FR"): EchoDraft {
  const hour = busiestHour(stats.hours_utc, offsetMinutes);
  const since = stats.first_message_at === undefined ? "aucun message" : new Date(stats.first_message_at * 1000).toLocaleDateString(locale, { dateStyle: "long" });
  return draft("diagnostic", `Activité de #${plainEcho(name)}`, `Les ${stats.window_days} derniers jours de ce salon, comptés par votre instance parmi les messages que vous pouvez voir.`, {
    command: "stats",
    fields: [
      { label: "Messages (30 j)", value: String(stats.messages) },
      { label: "Cette semaine", value: String(stats.messages_week) },
      { label: "Participants", value: String(stats.authors) },
      { label: "Vos messages", value: `${stats.mine} (${share(stats.mine, stats.messages)})` },
      { label: "Les plus actifs", value: authorLines(stats.top_authors, stats.messages) },
      { label: "Heure la plus active", value: hour === null ? "pas assez de messages" : `${String(hour).padStart(2, "0")} h – ${String((hour + 1) % 24).padStart(2, "0")} h` },
      { label: "Messages épinglés", value: String(stats.pinned) },
      { label: "Premier message", value: since },
    ],
    footer: "Les fils et les messages supprimés ne sont pas comptés.",
  });
}

export function guildStatsDraft(name: string, stats: GuildStatsInput, offsetMinutes: number, locale = "fr-FR"): EchoDraft {
  const hour = busiestHour(stats.hours_utc, offsetMinutes);
  const joined = stats.joined_at === undefined ? "inconnue" : new Date(stats.joined_at * 1000).toLocaleDateString(locale, { dateStyle: "long" });
  const top = stats.top_channels.slice(0, 3).map((channel) => `#${plainEcho(channel.channel_name)} (${channel.messages})`).join(", ");
  return draft("diagnostic", `Activité de ${plainEcho(name)}`, `Les ${stats.window_days} derniers jours sur ${plural(stats.visible_channels, "salon")} que vous pouvez voir.`, {
    command: "stats",
    fields: [
      { label: "Membres", value: `${stats.members} (${stats.new_members_week} cette semaine)` },
      { label: "Membre depuis", value: joined },
      { label: "Messages (30 j)", value: String(stats.messages) },
      { label: "Cette semaine", value: String(stats.messages_week) },
      { label: "Participants", value: String(stats.authors) },
      { label: "Vos messages", value: `${stats.mine} (${share(stats.mine, stats.messages)})` },
      { label: "Salons les plus actifs", value: top === "" ? "aucun" : top },
      { label: "Les plus actifs", value: authorLines(stats.top_authors, stats.messages) },
      { label: "Heure la plus active", value: hour === null ? "pas assez de messages" : `${String(hour).padStart(2, "0")} h – ${String((hour + 1) % 24).padStart(2, "0")} h` },
    ],
    footer: "Les salons que vous ne voyez pas ne sont jamais comptés.",
  });
}

export function nativeSuggestions(
  content: string,
  askEnabled: boolean,
  shadowed: ReadonlySet<string> = new Set(),
): NativeCommand[] {
  const spaced = NAMESPACE_PATTERN.exec(content);
  if (spaced !== null) {
    return nativeCommands(askEnabled).filter((command) => command.name !== "echo" && command.name.startsWith(spaced[1]));
  }
  const matched = NAME_PATTERN.exec(content);
  if (matched === null) {
    return [];
  }
  const typed = matched[1];
  return nativeCommands(askEnabled).filter(
    (command) => command.name.startsWith(typed) && !shadowed.has(command.name),
  );
}

export function nativeInsert(content: string, name: string): string {
  return NAMESPACE_PATTERN.test(content) ? `/echo ${name} ` : `/${name} `;
}

export function isNamespaced(input: string): boolean {
  return /^\/echo(?:\s|$)/.test(input.trim());
}

export function parseEchoCommand(input: string, askEnabled: boolean): ParsedCommand | null {
  const matched = COMMAND_PATTERN.exec(input.trim());
  if (matched === null) {
    return null;
  }
  let name = matched[1].toLowerCase();
  let args = (matched[2] ?? "").trim();
  if (name === "echo") {
    if (args === "") {
      return { name: "help", args: "" };
    }
    const sub = SUBCOMMAND_PATTERN.exec(args);
    if (sub === null || sub[1].toLowerCase() === "echo") {
      return null;
    }
    name = sub[1].toLowerCase();
    args = (sub[2] ?? "").trim();
  }
  const command = resolveNative(name, askEnabled);
  if (command === null || command.name === "echo") {
    return null;
  }
  return { name: command.name, args };
}

export function findNative(name: string, askEnabled: boolean): NativeCommand | null {
  const wanted = name.replace(/^\//, "").trim().toLowerCase();
  return resolveNative(wanted, askEnabled);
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

const DICE_TERM = /([+-])?(?:(\d{1,3})?d(\d{1,5}|%)(?:(kh|kl|k)(\d{1,3}))?|(\d{1,5}))/y;

export function rollFormula(
  spec: string,
  random: () => number,
): { ok: true; roll: FormulaRoll } | { ok: false; error: string } {
  const usage = "Format attendu : 2d20+5, 4d6kh3, 1d20 avantage, 2d6+1d4-1 ou d%.";
  let text = spec.trim().toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
  let mode: FormulaRoll["mode"] = "normal";
  const advantage = /\s*\b(avantage|adv|advantage)$/.exec(text);
  const disadvantage = /\s*\b(desavantage|dis|disadv|disadvantage)$/.exec(text);
  if (disadvantage !== null) {
    mode = "disadvantage";
    text = text.slice(0, disadvantage.index);
  } else if (advantage !== null) {
    mode = "advantage";
    text = text.slice(0, advantage.index);
  }
  text = text.trim().replace(/\s*([+-])\s*/g, "$1");
  if (text === "") {
    text = mode === "normal" ? "1d6" : "1d20";
  }
  if (text.startsWith("-") || /\s/.test(text)) {
    return { ok: false, error: usage };
  }
  const terms: DiceTerm[] = [];
  let modifier = 0;
  let index = 0;
  let dice = 0;
  while (index < text.length) {
    DICE_TERM.lastIndex = index;
    const found = DICE_TERM.exec(text);
    if (found === null || found[0] === "" || (index > 0 && found[1] === undefined)) {
      return { ok: false, error: usage };
    }
    index = DICE_TERM.lastIndex;
    const sign: 1 | -1 = found[1] === "-" ? -1 : 1;
    if (found[6] !== undefined) {
      modifier += sign * Number(found[6]);
      continue;
    }
    const count = found[2] === undefined ? 1 : Number(found[2]);
    const faces = found[3] === "%" ? 100 : Number(found[3]);
    const basic = rollDice(`${count}d${faces}`, random);
    if (!basic.ok) {
      return basic;
    }
    const keep = found[4] === undefined ? null : found[4] === "kl" ? "low" : "high";
    const keepCount = found[5] === undefined ? count : Number(found[5]);
    if (keep !== null && (keepCount < 1 || keepCount > count)) {
      return { ok: false, error: `On garde de 1 à ${count} dés sur ${count}.` };
    }
    terms.push({ sign, count, faces, keep, keepCount, rolls: basic.roll.rolls, kept: basic.roll.rolls.map(() => true), subtotal: 0 });
    dice += count;
    if (terms.length > DICE_MAX_TERMS) {
      return { ok: false, error: `${DICE_MAX_TERMS} groupes de dés au plus.` };
    }
  }
  if (terms.length === 0) {
    return { ok: false, error: usage };
  }
  if (Math.abs(modifier) > DICE_MAX_MODIFIER) {
    return { ok: false, error: `Le modificateur est borné à ±${DICE_MAX_MODIFIER}.` };
  }
  if (mode !== "normal") {
    const first = terms[0];
    if (terms.length !== 1 || first.count !== 1 || first.keep !== null) {
      return { ok: false, error: "L'avantage et le désavantage s'appliquent à un seul dé, par exemple 1d20 avantage." };
    }
    const second = rollDice(`1d${first.faces}`, random);
    if (!second.ok) {
      return second;
    }
    first.count = 2;
    first.rolls = [...first.rolls, ...second.roll.rolls];
    first.kept = [true, true];
    first.keep = mode === "advantage" ? "high" : "low";
    first.keepCount = 1;
    dice += 1;
  }
  if (dice > DICE_MAX_TOTAL) {
    return { ok: false, error: `${DICE_MAX_TOTAL} dés au plus par lancer.` };
  }
  for (const term of terms) {
    if (term.keep !== null) {
      const order = term.rolls.map((value, position) => ({ value, position }));
      order.sort((a, b) => (term.keep === "high" ? b.value - a.value : a.value - b.value) || a.position - b.position);
      const chosen = new Set(order.slice(0, term.keepCount).map((entry) => entry.position));
      term.kept = term.rolls.map((_, position) => chosen.has(position));
    }
    term.subtotal = term.sign * term.rolls.reduce((sum, value, position) => sum + (term.kept[position] ? value : 0), 0);
  }
  const total = terms.reduce((sum, term) => sum + term.subtotal, 0) + modifier;
  const shown = terms
    .map((term, position) => {
      const keep = term.keep === null || mode !== "normal" ? "" : `${term.keep === "high" ? "kh" : "kl"}${term.keepCount}`;
      const dieSpec = `${mode !== "normal" ? 1 : term.count}d${term.faces}${keep}`;
      return `${position === 0 ? (term.sign < 0 ? "-" : "") : term.sign < 0 ? "-" : "+"}${dieSpec}`;
    })
    .join("");
  const modifierSpec = modifier === 0 ? "" : modifier > 0 ? `+${modifier}` : String(modifier);
  return { ok: true, roll: { spec: `${shown}${modifierSpec}${mode === "advantage" ? " avantage" : mode === "disadvantage" ? " désavantage" : ""}`, mode, terms, modifier, total } };
}

export function formulaLabel(roll: FormulaRoll): string {
  const simple = roll.terms.length === 1 && roll.terms[0].keep === null && roll.terms[0].sign === 1;
  if (simple) {
    const term = roll.terms[0];
    return rollLabel({ count: term.count, faces: term.faces, modifier: roll.modifier, rolls: term.rolls, total: roll.total });
  }
  const parts = roll.terms.map((term, position) => {
    const values = term.rolls.map((value, index) => (term.kept[index] ? String(value) : `(${value})`)).join(", ");
    const sign = position === 0 ? (term.sign < 0 ? "− " : "") : term.sign < 0 ? " − " : " + ";
    return `${sign}[${values}]`;
  });
  const modifier = roll.modifier === 0 ? "" : roll.modifier > 0 ? ` + ${roll.modifier}` : ` − ${-roll.modifier}`;
  return `${roll.spec} : ${parts.join("")}${modifier} = ${roll.total}`;
}

export function coinFlip(random: () => number): "Pile" | "Face" {
  return random() < 0.5 ? "Pile" : "Face";
}

export function coinFlips(count: number, random: () => number): CoinFlips {
  const bounded = Math.min(Math.max(Math.trunc(count), 1), COIN_MAX);
  const flips = Array.from({ length: bounded }, () => coinFlip(random));
  const pile = flips.filter((flip) => flip === "Pile").length;
  return { flips, pile, face: bounded - pile };
}

export function randomIndex(length: number, random: () => number): number {
  return Math.min(length - 1, Math.max(0, Math.floor(random() * length)));
}

export function shuffled<T>(list: readonly T[], random: () => number): T[] {
  const copy = [...list];
  for (let index = copy.length - 1; index > 0; index -= 1) {
    const other = randomIndex(index + 1, random);
    [copy[index], copy[other]] = [copy[other], copy[index]];
  }
  return copy;
}

export function parseChoices(args: string): string[] {
  const text = args.trim();
  if (text === "") {
    return [];
  }
  if (/^["“«„]/.test(text)) {
    const split = quotedArguments(text);
    return split.ok ? split.parts.filter((part) => part !== "") : [];
  }
  const separator = /[|;,]/.test(text) ? /[|;,]/ : /\s+ou\s+|\s+or\s+/i.test(text) ? /\s+ou\s+|\s+or\s+/i : /\s+/;
  return text
    .split(separator)
    .map((part) => part.replace(/\s+/g, " ").trim())
    .filter((part) => part !== "");
}

export function splitTeams(names: readonly string[], teams: number, random: () => number): string[][] {
  const count = Math.min(Math.max(Math.trunc(teams), 2), Math.max(2, Math.min(TEAM_MAX, names.length)));
  const mixed = shuffled(names, random);
  const result: string[][] = Array.from({ length: count }, () => []);
  mixed.forEach((name, index) => result[index % count].push(name));
  return result;
}

export function parseTeam(args: string): { teams: number; names: string[] } {
  const words = args.trim().split(/\s+/).filter((word) => word !== "");
  const teams = /^\d{1,2}$/.test(words[0] ?? "") ? Number(words[0]) : 2;
  const rest = /^\d{1,2}$/.test(words[0] ?? "") ? words.slice(1).join(" ") : args.trim();
  return { teams, names: parseChoices(rest) };
}

export const PASSWORD_LETTERS = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
export const PASSWORD_DIGITS = "23456789";
export const PASSWORD_SYMBOLS = "!#$%&*+-=?@^_~";

export function parsePassword(args: string): { ok: true; length: number; symbols: boolean } | { ok: false; error: string } {
  const words = args.trim().toLowerCase().split(/\s+/).filter((word) => word !== "");
  let length = 20;
  let symbols = true;
  for (const word of words) {
    if (/^\d{1,3}$/.test(word)) {
      length = Number(word);
    } else if (word === "simple" || word === "sans-symboles" || word === "alnum") {
      symbols = false;
    } else {
      return { ok: false, error: "Usage : /password [longueur de 8 à 128] [simple]." };
    }
  }
  if (length < PASSWORD_MIN || length > PASSWORD_MAX) {
    return { ok: false, error: `Un mot de passe fait de ${PASSWORD_MIN} à ${PASSWORD_MAX} caractères.` };
  }
  return { ok: true, length, symbols };
}

export function makePassword(length: number, symbols: boolean, random: () => number): string {
  const groups = symbols ? [PASSWORD_LETTERS, PASSWORD_DIGITS, PASSWORD_SYMBOLS] : [PASSWORD_LETTERS, PASSWORD_DIGITS];
  const alphabet = groups.join("");
  const characters = groups.map((group) => group[randomIndex(group.length, random)]);
  while (characters.length < length) {
    characters.push(alphabet[randomIndex(alphabet.length, random)]);
  }
  return shuffled(characters, random).join("");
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
  return { ok: true, secs, note: clipChars(note, 256) };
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

export function echoSegments(text: string, stamp: StampFormatter | null = null): EchoSegment[] {
  const segments: EchoSegment[] = [];
  const pattern = /\*\*([^*\n]+)\*\*|`([^`\n]+)`|<t:(-?\d{1,13})(?::([tTdDfFR]))?>/g;
  let last = 0;
  for (const found of text.matchAll(pattern)) {
    const at = found.index ?? 0;
    if (at > last) {
      segments.push({ kind: "text", text: text.slice(last, at) });
    }
    if (found[1] !== undefined) {
      segments.push({ kind: "bold", text: found[1] });
    } else if (found[2] !== undefined) {
      segments.push({ kind: "code", text: found[2] });
    } else {
      segments.push({ kind: "stamp", text: stamp === null ? found[0] : stamp(Number(found[3]), found[4] ?? "f") });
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
    buttons: [],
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
      footer: until === null ? null : `Fin de l'exclusion : ${new Date(until).toLocaleString(failure.locale ?? "fr-FR")}.`,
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
  if (status === 403 && place === "call") {
    const peer = failure.peerName ?? "Cette personne";
    if (failure.blockedByMe) {
      return draft("info", "Vous avez bloqué cette personne", `Débloquez **${peer}** pour l'appeler à nouveau.`, {
        action: { kind: "open-blocked", label: "Voir les personnes bloquées" },
      });
    }
    return draft("info", "Appel impossible", `**${peer}** n'accepte pas vos appels pour le moment : ses réglages de confidentialité ou un blocage l'empêchent.`, {
      action: { kind: "open-privacy", label: "Ouvrir Confidentialité" },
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
  if (status === 0) {
    return draft("warning", "Serveur injoignable", "La demande n'a pas pu partir : vérifiez votre connexion puis réessayez.");
  }
  return draft("warning", "Action refusée", message === "" ? `Le serveur a répondu ${status}.` : message);
}

export function helpGroup(topic: string): NativeGroup | null {
  const wanted = topic.trim().toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
  return GROUP_WORDS[wanted] ?? null;
}

function helpButtons(askEnabled: boolean, current: NativeGroup | null): EchoButton[] {
  const groups = (Object.keys(GROUP_LABELS) as NativeGroup[]).filter((group) => askEnabled || group !== "ai");
  return [
    { kind: "help" as const, label: "Tout", payload: "", primary: current === null },
    ...groups.map((group) => ({ kind: "help" as const, label: GROUP_LABELS[group], payload: group, primary: current === group })),
  ];
}

export function helpDraft(topic: string, askEnabled: boolean, botCommands: readonly { name: string; description: string; origin: string }[]): EchoDraft {
  const wanted = topic.trim();
  const group = wanted === "" ? null : helpGroup(wanted);
  if (wanted !== "" && group === null) {
    const native = findNative(wanted, askEnabled);
    if (native !== null) {
      const aliases = (native.aliases ?? []).map((alias) => `/${alias}`).join(", ");
      return draft("info", `Aide : /${native.name}`, native.description, {
        fields: [
          { label: "Utilisation", value: native.usage },
          ...(aliases === "" ? [] : [{ label: "Alias", value: aliases }]),
          ...(native.examples ?? []).map((example, index) => ({ label: `Exemple ${index + 1}`, value: example })),
          { label: "Catégorie", value: GROUP_LABELS[native.group] },
        ],
        footer: `Tapez /echo ${native.name} si un robot du serveur utilise aussi /${native.name}.`,
        command: "help",
        buttons: helpButtons(askEnabled, native.group),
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
      buttons: helpButtons(askEnabled, null),
    });
  }
  const listed = nativeCommands(askEnabled).filter((command) => group === null || command.group === group);
  const fields: EchoField[] = listed.map((command) => ({
    label: command.usage,
    value: command.description,
    group: GROUP_LABELS[command.group],
  }));
  if (group === null) {
    for (const command of botCommands) {
      fields.push({ label: `/${command.name}`, value: `${command.description} (${command.origin})`, group: "Robots du serveur" });
    }
    for (const shortcut of SHORTCUTS) {
      fields.push({ label: shortcut.label, value: shortcut.value, group: "Raccourcis" });
    }
  }
  return draft("info", group === null ? "Commandes d'Echo" : `Commandes d'Echo : ${GROUP_LABELS[group]}`, group === null
    ? "Voici les commandes disponibles ici, celles des robots du serveur et les raccourcis principaux. Filtrez par catégorie avec les boutons, ou tapez /help <commande>. Les horodatages <t:UNIX:R> s'affichent dans le fuseau de chacun."
    : `${listed.length} commande${listed.length > 1 ? "s" : ""} dans cette catégorie. Tapez /help <commande> pour le détail et des exemples.`, {
    fields,
    footer: "Les réponses d'Echo ne sont visibles que par vous et ne sont jamais enregistrées.",
    command: "help",
    buttons: helpButtons(askEnabled, group),
  });
}

export function snowflakeDate(id: string, epochMs: number): Date | null {
  try {
    return new Date(Number(BigInt(id) >> 22n) + epochMs);
  } catch {
    return null;
  }
}
