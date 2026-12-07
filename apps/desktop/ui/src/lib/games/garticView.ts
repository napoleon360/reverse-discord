import type { Id } from "../api";

export type GarticPhase = "lobby" | "playing" | "reveal" | "match_over";
export type GarticTask = "write" | "draw";
export type GarticPace = "classic" | "express" | "custom";
export type GarticOptions = { pace: GarticPace; write_s: number; draw_s: number; post_summary: boolean; announce: boolean };

export type GarticPlay = {
  step: number;
  steps: number;
  task: GarticTask | null;
  prompt: { task: GarticTask; text: string | null; blank: boolean; background: string } | null;
  draft: { text: string; background: string; done: boolean; points: number } | null;
  ready: number;
  total: number;
  deadlineMs: number | null;
};

export type GarticPage = {
  index: number;
  task: GarticTask;
  author: Id | null;
  text: string;
  blank: boolean;
  reactions: Record<string, number>;
  mine: string | null;
};

export type GarticAlbum = {
  notebook: number;
  cursor: number;
  auto: boolean;
  notebooks: { owner: Id | null; pages: number }[];
  pages: GarticPage[];
};

export type GarticView = {
  phase: GarticPhase;
  options: GarticOptions;
  match: number;
  serverNow: number;
  solo: boolean;
  players: Id[];
  play: GarticPlay | null;
  album: GarticAlbum | null;
};

export const WRITE_CHOICES: readonly number[] = [20, 30, 45, 60, 90, 120];
export const DRAW_CHOICES: readonly number[] = [30, 45, 60, 90, 120, 150, 180];
export const PACES: ReadonlyArray<{ value: GarticPace; label: string; write: number; draw: number }> = [
  { value: "classic", label: "Classique", write: 45, draw: 90 },
  { value: "express", label: "Express", write: 30, draw: 45 },
  { value: "custom", label: "Sur mesure", write: 45, draw: 90 },
];
export const REACTIONS: ReadonlyArray<{ key: string; label: string; glyph: string }> = [
  { key: "rire", label: "Hilarant", glyph: "M8 14s1.5 2 4 2 4-2 4-2M9 9h.01M15 9h.01" },
  { key: "bravo", label: "Bravo", glyph: "M7 11v8a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1h3zm0 0 4-8a2 2 0 0 1 2 2v4h5a2 2 0 0 1 2 2.3l-1.3 7A2 2 0 0 1 16.7 20H7" },
  { key: "coeur", label: "J'adore", glyph: "M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z" },
  { key: "surprise", label: "Inattendu", glyph: "M12 16a1.5 1.5 0 1 0 0-.1M9 9h.01M15 9h.01" },
  { key: "feu", label: "Génial", glyph: "M12 3c1 3 5 5 5 10a5 5 0 0 1-10 0c0-2.5 1.5-4 2.5-5 .5 2 1.5 3 2.5 3 0-3-1-5 0-8z" },
];
export const TEXT_MAX = 120;

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function asNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function asTask(value: unknown): GarticTask | null {
  return value === "write" || value === "draw" ? value : null;
}

function asText(value: unknown): string {
  return typeof value === "string" ? value : "";
}

export function parseGarticOptions(value: unknown): GarticOptions {
  const raw = asObject(value) ?? {};
  const pace = raw.pace === "express" || raw.pace === "custom" ? raw.pace : "classic";
  return {
    pace,
    write_s: asNumber(raw.write_s, 45),
    draw_s: asNumber(raw.draw_s, 90),
    post_summary: raw.post_summary === true,
    announce: raw.announce !== false,
  };
}

function parsePlay(value: unknown): GarticPlay | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  const prompt = asObject(raw.prompt);
  const draft = asObject(raw.draft);
  const promptTask = asTask(prompt?.task);
  return {
    step: asNumber(raw.step, 0),
    steps: asNumber(raw.steps, 1),
    task: asTask(raw.task),
    prompt:
      prompt !== null && promptTask !== null
        ? { task: promptTask, text: typeof prompt.text === "string" ? prompt.text : null, blank: prompt.blank === true, background: asText(prompt.background) || "#ffffff" }
        : null,
    draft:
      draft === null
        ? null
        : { text: asText(draft.text), background: asText(draft.background) || "#ffffff", done: draft.done === true, points: asNumber(draft.points, 0) },
    ready: asNumber(raw.ready, 0),
    total: asNumber(raw.total, 0),
    deadlineMs: typeof raw.deadline_ms === "number" ? raw.deadline_ms : null,
  };
}

function parseAlbum(value: unknown): GarticAlbum | null {
  const raw = asObject(value);
  if (raw === null) {
    return null;
  }
  return {
    notebook: asNumber(raw.notebook, 0),
    cursor: asNumber(raw.cursor, 0),
    auto: raw.auto === true,
    notebooks: (Array.isArray(raw.notebooks) ? raw.notebooks : []).map((entry) => {
      const notebook = asObject(entry) ?? {};
      return { owner: typeof notebook.owner === "string" ? notebook.owner : null, pages: asNumber(notebook.pages, 0) };
    }),
    pages: (Array.isArray(raw.pages) ? raw.pages : [])
      .map((entry) => asObject(entry))
      .filter((entry): entry is Record<string, unknown> => entry !== null)
      .map((entry, position) => {
        const counts = asObject(entry.reactions) ?? {};
        return {
          index: asNumber(entry.index, position),
          task: asTask(entry.task) ?? "write",
          author: typeof entry.author === "string" ? entry.author : null,
          text: asText(entry.text),
          blank: entry.blank === true,
          reactions: Object.fromEntries(Object.entries(counts).filter((pair): pair is [string, number] => typeof pair[1] === "number")),
          mine: typeof entry.mine === "string" ? entry.mine : null,
        };
      }),
  };
}

export function parseGartic(value: Record<string, unknown>): GarticView | null {
  if (value.kind !== "gartic") {
    return null;
  }
  const phases: GarticPhase[] = ["lobby", "playing", "reveal", "match_over"];
  const phase = phases.find((entry) => entry === value.phase) ?? "lobby";
  return {
    phase,
    options: parseGarticOptions(value.options),
    match: asNumber(value.match, 0),
    serverNow: asNumber(value.server_now, 0),
    solo: value.solo === true,
    players: Array.isArray(value.players) ? value.players.filter((entry): entry is Id => typeof entry === "string") : [],
    play: parsePlay(value.play),
    album: parseAlbum(value.album),
  };
}

export function pageEntries(journal: Record<string, unknown>[], page: number): Record<string, unknown>[] {
  return journal.filter((entry) => entry.t === "op" && entry.page === page).map((entry) => ({ t: "op", op: entry.op }));
}

export function stepLabel(play: GarticPlay): string {
  return `Étape ${play.step + 1} sur ${play.steps}`;
}

export function paceSeconds(options: GarticOptions, task: GarticTask): number {
  const preset = PACES.find((entry) => entry.value === options.pace);
  if (options.pace === "custom" || preset === undefined) {
    return task === "write" ? options.write_s : options.draw_s;
  }
  return task === "write" ? preset.write : preset.draw;
}

export function playersNeeded(count: number): string {
  if (count <= 1) {
    return "Entraînement en solo : quatre pages à enchaîner, à exporter sur cet appareil à la fin.";
  }
  if (count === 2) {
    return "Mode duo : chaque carnet fait quatre pages, vous alternez phrase et dessin.";
  }
  return `${count} joueurs : chaque carnet passe une fois entre toutes les mains.`;
}

export type ExportPage = { kind: "text"; text: string; author: string } | { kind: "image"; url: string; author: string };

function wrap(context: CanvasRenderingContext2D, text: string, width: number): string[] {
  const lines: string[] = [];
  let line = "";
  for (const word of text.split(/\s+/)) {
    const next = line === "" ? word : `${line} ${word}`;
    if (context.measureText(next).width > width && line !== "") {
      lines.push(line);
      line = word;
    } else {
      line = next;
    }
  }
  if (line !== "") {
    lines.push(line);
  }
  return lines;
}

function loadImage(url: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    image.src = url;
  });
}

export async function composeNotebook(title: string, pages: ExportPage[]): Promise<Blob | null> {
  const width = 960;
  const pageHeight = 540;
  const gap = 56;
  const head = 72;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = head + pages.length * (pageHeight + gap);
  const context = canvas.getContext("2d");
  if (context === null) {
    return null;
  }
  context.fillStyle = "#f7f3e8";
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.fillStyle = "#1f2430";
  context.font = "600 28px system-ui, sans-serif";
  context.fillText(title, 32, 46);
  let top = head;
  for (const page of pages) {
    context.fillStyle = "#5b6070";
    context.font = "500 18px system-ui, sans-serif";
    context.fillText(page.author, 32, top + 24);
    const box = top + 36;
    if (page.kind === "image") {
      const image = await loadImage(page.url);
      if (image !== null) {
        context.drawImage(image, 32, box, width - 64, pageHeight - 48);
      }
    } else {
      context.fillStyle = "#ffffff";
      context.fillRect(32, box, width - 64, pageHeight - 48);
      context.fillStyle = "#1f2430";
      context.font = "500 34px system-ui, sans-serif";
      const lines = wrap(context, page.text, width - 128);
      lines.forEach((line, index) => context.fillText(line, 64, box + 80 + index * 46));
    }
    top += pageHeight + gap;
  }
  return new Promise((resolve) => canvas.toBlob((blob) => resolve(blob), "image/png"));
}

export function notebookFileName(owner: string, at: Date): string {
  const safe = owner
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/[^A-Za-z0-9]+/g, "-")
    .replace(/^-|-$/g, "")
    .slice(0, 40);
  const stamp = `${at.getFullYear()}${String(at.getMonth() + 1).padStart(2, "0")}${String(at.getDate()).padStart(2, "0")}`;
  return `carnet-${safe === "" ? "rcord" : safe}-${stamp}.png`;
}
