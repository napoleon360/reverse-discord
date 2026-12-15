import type { IconName } from "../icons";

export type LobbyGame = "chess" | "connect4" | "poker" | "sketch" | "trivia" | "codenames" | "gartic" | "petitbac";

export type RuleStep = { icon: IconName; title: string; text: string };

export type BuiltinPreset = { id: string; label: string; hint: string; patch: Record<string, unknown> };

export type FieldRule =
  | { kind: "one"; values: readonly (string | number)[] }
  | { kind: "flag" }
  | { kind: "int"; min: number; max: number }
  | { kind: "texts"; max: number; chars: number }
  | { kind: "many"; values: readonly string[]; max: number }
  | { kind: "group"; fields: PresetSpec };

export type PresetSpec = { readonly [key: string]: FieldRule };

export type SavedPreset = { name: string; options: Record<string, unknown>; at: number };

export type GameShelf = { last: SavedPreset | null; saved: SavedPreset[] };

export type PresetShelves = Partial<Record<LobbyGame, GameShelf>>;

export type PetitBacPack = "classic" | "pop" | "complete" | "all" | "none";

export const LOBBY_GAMES: readonly LobbyGame[] = ["chess", "connect4", "poker", "sketch", "trivia", "codenames", "gartic", "petitbac"];
export const PERSONAL_MAX = 5;
export const PRESET_NAME_MAX = 32;
export const PRESET_BYTES_MAX = 4096;
export const LAST_PRESET_NAME = "Derniers réglages";

export const RULE_STEPS: Readonly<Record<LobbyGame, readonly RuleStep[]>> = {
  chess: [
    { icon: "clock", title: "Choisissez la cadence", text: "Une pendule par joueur, ou une partie amicale sans pendule." },
    { icon: "grid", title: "Jouez chacun votre tour", text: "Glissez ou cliquez une pièce : seuls les coups légaux sont acceptés." },
    { icon: "crown", title: "Matez le roi adverse", text: "Mat, abandon ou temps écoulé ; nulle par accord, pat ou répétition." },
  ],
  connect4: [
    { icon: "arrow-down", title: "Lâchez un jeton", text: "Choisissez une colonne : le jeton tombe tout en bas." },
    { icon: "grid", title: "Alignez-en quatre", text: "À l'horizontale, à la verticale ou en diagonale." },
    { icon: "crown", title: "Remportez la série", text: "Le premier joueur alterne à chaque manche." },
  ],
  poker: [
    { icon: "cards", title: "Recevez deux cartes", text: "Elles ne sont visibles que de vous, jamais des autres places." },
    { icon: "activity", title: "Misez sur quatre tours", text: "Préflop, flop, turn et river : parole, suivre, relancer ou se coucher." },
    { icon: "crown", title: "Raflez le pot", text: "La meilleure main de cinq cartes l'emporte, ou le dernier encore en jeu." },
  ],
  sketch: [
    { icon: "pencil", title: "Dessinez un mot", text: "Le dessinateur choisit l'un des trois mots secrets proposés." },
    { icon: "message", title: "Devinez au plus vite", text: "Tapez vos propositions : « Vous chauffez ! » signale un mot proche." },
    { icon: "star", title: "Marquez des points", text: "Plus vous trouvez tôt, plus vous gagnez ; le dessinateur aussi." },
  ],
  trivia: [
    { icon: "help", title: "Lisez la question", text: "Quatre choix, une seule bonne réponse." },
    { icon: "clock", title: "Répondez vite", text: "Touches 1 à 4 ou clic : la vitesse et les séries rapportent des points." },
    { icon: "crown", title: "Montez sur le podium", text: "Le classement s'affiche à la fin, avec la révision des erreurs." },
  ],
  codenames: [
    { icon: "users", title: "Formez deux équipes", text: "Chaque Maître-Espion voit la clé secrète de la grille." },
    { icon: "key", title: "Un mot, un nombre", text: "L'indice relie plusieurs mots de la couleur de son équipe." },
    { icon: "alert", title: "Évitez l'Assassin", text: "Trouvez tous vos agents avant l'autre équipe, sans toucher l'Assassin." },
  ],
  gartic: [
    { icon: "pencil", title: "Écrivez une phrase", text: "Drôle ou étrange : votre voisin devra la dessiner." },
    { icon: "image", title: "Dessinez, puis devinez", text: "Chaque page ne montre que la précédente, rien de plus." },
    { icon: "notebook", title: "Découvrez l'album", text: "Les carnets se dévoilent pour tout le salon à la fin." },
  ],
  petitbac: [
    { icon: "hash", title: "Une lettre est tirée", text: "Toutes les réponses de la manche commencent par elle." },
    { icon: "pencil", title: "Remplissez la grille", text: "Sept catégories par manche ; le premier qui a fini crie « Stop ! »." },
    { icon: "check", title: "Validez ensemble", text: "10 points pour une réponse unique, 5 si elle est partagée ; contestez au besoin." },
  ],
};

export const BUILTIN_PRESETS: Readonly<Record<LobbyGame, readonly BuiltinPreset[]>> = {
  chess: [
    { id: "express", label: "Express", hint: "Blitz 3+2, une partie", patch: { series: "single", rules: { base_s: 180, increment_s: 2 } } },
    { id: "classic", label: "Classique", hint: "Rapide 10+0, une partie", patch: { series: "single", rules: { base_s: 600, increment_s: 0 } } },
    { id: "match", label: "Match", hint: "Rapide 10+5, au meilleur des 3", patch: { series: "bo3", rules: { base_s: 600, increment_s: 5 } } },
    {
      id: "friendly",
      label: "Amicale",
      hint: "Sans pendule, reprise de coup permise",
      patch: { series: "single", rules: { base_s: 0, increment_s: 0, takeback: true } },
    },
  ],
  connect4: [
    { id: "express", label: "Express", hint: "15 s par coup, une manche", patch: { series: "single", rules: { turn_s: 15 } } },
    { id: "classic", label: "Classique", hint: "30 s par coup, une manche", patch: { series: "single", rules: { turn_s: 30 } } },
    { id: "match", label: "Match", hint: "30 s par coup, au meilleur des 3", patch: { series: "bo3", rules: { turn_s: 30 } } },
    { id: "relaxed", label: "Détente", hint: "Sans limite de temps", patch: { series: "single", rules: { turn_s: 0 } } },
  ],
  poker: [
    {
      id: "express",
      label: "Express",
      hint: "Tapis de 500, blindes qui montent toutes les 5 min, 15 s",
      patch: { stack: 500, small_blind: 10, progression: "minutes", every: 5, turn_s: 15 },
    },
    {
      id: "classic",
      label: "Classique",
      hint: "Tapis de 1 000, blindes 10/20 fixes, 30 s",
      patch: { stack: 1000, small_blind: 10, progression: "off", every: 0, turn_s: 30 },
    },
    {
      id: "tournament",
      label: "Tournoi",
      hint: "Tapis de 2 000, blindes qui montent toutes les 20 mains",
      patch: { stack: 2000, small_blind: 10, progression: "hands", every: 20, turn_s: 30 },
    },
  ],
  sketch: [
    { id: "express", label: "Express", hint: "2 manches, 60 s pour dessiner", patch: { rounds: 2, draw_s: 60, hints: 2 } },
    { id: "classic", label: "Classique", hint: "3 manches, 75 s, 2 lettres d'indice", patch: { rounds: 3, draw_s: 75, hints: 2 } },
    { id: "marathon", label: "Marathon", hint: "5 manches, 90 s, 1 lettre d'indice", patch: { rounds: 5, draw_s: 90, hints: 1 } },
  ],
  trivia: [
    { id: "express", label: "Express", hint: "5 questions, 15 s chacune", patch: { count: 5, answer_s: 15 } },
    { id: "classic", label: "Classique", hint: "10 questions, 20 s chacune", patch: { count: 10, answer_s: 20 } },
    { id: "marathon", label: "Marathon", hint: "20 questions, 20 s chacune", patch: { count: 20, answer_s: 20 } },
  ],
  codenames: [
    { id: "relaxed", label: "Détente", hint: "Sans minuteur, 9 tours en coopération", patch: { timer_s: 0, coop_turns: 9 } },
    { id: "timed", label: "Chrono", hint: "90 s par étape, 9 tours en coopération", patch: { timer_s: 90, coop_turns: 9 } },
    { id: "express", label: "Express", hint: "60 s par étape, 7 tours en coopération", patch: { timer_s: 60, coop_turns: 7 } },
  ],
  gartic: [
    { id: "classic", label: "Classique", hint: "45 s pour écrire, 90 s pour dessiner", patch: { pace: "classic", write_s: 45, draw_s: 90 } },
    { id: "express", label: "Express", hint: "30 s pour écrire, 45 s pour dessiner", patch: { pace: "express", write_s: 30, draw_s: 45 } },
    { id: "relaxed", label: "Détente", hint: "90 s pour écrire, 150 s pour dessiner", patch: { pace: "custom", write_s: 90, draw_s: 150 } },
  ],
  petitbac: [
    { id: "express", label: "Express", hint: "3 manches de 60 s", patch: { rounds: 3, timer_s: 60 } },
    { id: "classic", label: "Classique", hint: "5 manches de 75 s", patch: { rounds: 5, timer_s: 75 } },
    { id: "marathon", label: "Marathon", hint: "8 manches de 90 s", patch: { rounds: 8, timer_s: 90 } },
  ],
};

export const PETITBAC_PACK_IDS: Readonly<Record<"classic" | "pop", readonly string[]>> = {
  classic: ["prenom", "pays", "ville", "animal", "fruit-ou-legume", "metier", "objet", "couleur"],
  pop: [
    "film-ou-serie",
    "chanteur-ou-groupe",
    "personnage-celebre",
    "personnage-de-fiction",
    "heros-de-dessin-anime",
    "marque",
    "jeu-ou-jouet",
    "sport",
  ],
};

export const PETITBAC_PACKS: ReadonlyArray<{ value: PetitBacPack; label: string; hint: string }> = [
  { value: "classic", label: "Classique 8", hint: "Les huit catégories de la grille traditionnelle" },
  { value: "pop", label: "Culture Pop", hint: "Films, musique, héros et personnalités" },
  { value: "complete", label: "Complet", hint: "Toute la liste de rcord, dans son ordre" },
  { value: "all", label: "Tout cocher", hint: "Ajoute toute la liste sans retirer vos catégories" },
  { value: "none", label: "Tout vider", hint: "Repartez d'une grille vide" },
];

function asObject(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
}

function sameValue(left: unknown, right: unknown): boolean {
  if (Array.isArray(left) || Array.isArray(right)) {
    return Array.isArray(left) && Array.isArray(right) && left.length === right.length && left.every((entry, index) => sameValue(entry, right[index]));
  }
  const leftObject = asObject(left);
  const rightObject = asObject(right);
  if (leftObject !== null || rightObject !== null) {
    return leftObject !== null && rightObject !== null && matchesPatch(leftObject, rightObject) && matchesPatch(rightObject, leftObject);
  }
  return Object.is(left, right);
}

export function matchesPatch(current: Record<string, unknown>, patch: Record<string, unknown>): boolean {
  return Object.entries(patch).every(([key, expected]) => {
    const nested = asObject(expected);
    const actual = current[key];
    if (nested !== null && !Array.isArray(expected)) {
      const inner = asObject(actual);
      return inner !== null && matchesPatch(inner, nested);
    }
    return sameValue(actual, expected);
  });
}

export function activePreset(presets: readonly BuiltinPreset[], current: Record<string, unknown>): string | null {
  return presets.find((preset) => matchesPatch(current, preset.patch))?.id ?? null;
}

function fieldValue(value: unknown, rule: FieldRule): unknown {
  switch (rule.kind) {
    case "one":
      return rule.values.some((allowed) => Object.is(allowed, value)) ? value : undefined;
    case "flag":
      return typeof value === "boolean" ? value : undefined;
    case "int":
      return typeof value === "number" && Number.isInteger(value) && value >= rule.min && value <= rule.max ? value : undefined;
    case "texts": {
      if (!Array.isArray(value) || value.length > rule.max) {
        return undefined;
      }
      const texts = value.filter((entry): entry is string => typeof entry === "string" && entry.trim() !== "" && [...entry].length <= rule.chars);
      return texts.length === value.length ? texts : undefined;
    }
    case "many": {
      if (!Array.isArray(value) || value.length > rule.max) {
        return undefined;
      }
      return value.every((entry) => typeof entry === "string" && rule.values.includes(entry)) ? [...value] : undefined;
    }
    case "group": {
      const restored = restoreOptions(value, rule.fields);
      return restored ?? undefined;
    }
  }
}

export function restoreOptions(raw: unknown, spec: PresetSpec): Record<string, unknown> | null {
  const source = asObject(raw);
  if (source === null) {
    return null;
  }
  const restored: Record<string, unknown> = {};
  for (const [key, rule] of Object.entries(spec)) {
    if (!(key in source)) {
      continue;
    }
    const value = fieldValue(source[key], rule);
    if (value !== undefined) {
      restored[key] = value;
    }
  }
  return Object.keys(restored).length > 0 ? restored : null;
}

export function pickOptions(current: Record<string, unknown>, spec: PresetSpec): Record<string, unknown> {
  const picked: Record<string, unknown> = {};
  for (const [key, rule] of Object.entries(spec)) {
    if (!(key in current)) {
      continue;
    }
    const value = current[key];
    if (rule.kind === "group") {
      const inner = asObject(value);
      if (inner !== null) {
        picked[key] = pickOptions(inner, rule.fields);
      }
    } else {
      picked[key] = Array.isArray(value) ? [...value] : value;
    }
  }
  return picked;
}

export function presetName(raw: string): string | null {
  const name = raw.trim().replace(/\s+/g, " ");
  const length = [...name].length;
  if (length === 0 || length > PRESET_NAME_MAX || /[<>]/.test(name)) {
    return null;
  }
  return name;
}

function foldName(name: string): string {
  return name.normalize("NFKD").replace(/\p{M}/gu, "").toLocaleLowerCase("fr");
}

function parseSaved(value: unknown): SavedPreset | null {
  const raw = asObject(value);
  if (raw === null || typeof raw.name !== "string") {
    return null;
  }
  const name = presetName(raw.name);
  const options = asObject(raw.options);
  if (name === null || options === null || JSON.stringify(options).length > PRESET_BYTES_MAX) {
    return null;
  }
  return { name, options, at: typeof raw.at === "number" && Number.isFinite(raw.at) ? raw.at : 0 };
}

export function readShelves(raw: string | null): PresetShelves {
  if (raw === null) {
    return {};
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return {};
  }
  const games = asObject(asObject(parsed)?.games);
  if (games === null) {
    return {};
  }
  const shelves: PresetShelves = {};
  for (const game of LOBBY_GAMES) {
    const shelf = asObject(games[game]);
    if (shelf === null) {
      continue;
    }
    const saved = (Array.isArray(shelf.saved) ? shelf.saved : [])
      .map(parseSaved)
      .filter((entry): entry is SavedPreset => entry !== null)
      .slice(0, PERSONAL_MAX);
    shelves[game] = { last: parseSaved(shelf.last), saved };
  }
  return shelves;
}

export function writeShelves(shelves: PresetShelves): string {
  return JSON.stringify({ version: 1, games: shelves });
}

export function shelfOf(shelves: PresetShelves, game: LobbyGame): GameShelf {
  return shelves[game] ?? { last: null, saved: [] };
}

export type SaveOutcome = { ok: true; shelves: PresetShelves; replaced: boolean } | { ok: false; reason: string };

export function withSaved(shelves: PresetShelves, game: LobbyGame, rawName: string, options: Record<string, unknown>, at: number): SaveOutcome {
  const name = presetName(rawName);
  if (name === null) {
    return { ok: false, reason: `Donnez un nom de 1 à ${PRESET_NAME_MAX} caractères, sans chevrons.` };
  }
  if (foldName(name) === foldName(LAST_PRESET_NAME)) {
    return { ok: false, reason: `« ${LAST_PRESET_NAME} » est réservé : choisissez un autre nom.` };
  }
  if (JSON.stringify(options).length > PRESET_BYTES_MAX) {
    return { ok: false, reason: "Ces réglages sont trop volumineux pour être enregistrés." };
  }
  const shelf = shelfOf(shelves, game);
  const replaced = shelf.saved.some((entry) => foldName(entry.name) === foldName(name));
  if (!replaced && shelf.saved.length >= PERSONAL_MAX) {
    return { ok: false, reason: `${PERSONAL_MAX} préréglages au plus par jeu : supprimez-en un d'abord.` };
  }
  const entry: SavedPreset = { name, options, at };
  const saved = replaced ? shelf.saved.map((current) => (foldName(current.name) === foldName(name) ? entry : current)) : [...shelf.saved, entry];
  return { ok: true, replaced, shelves: { ...shelves, [game]: { last: shelf.last, saved } } };
}

export function withoutSaved(shelves: PresetShelves, game: LobbyGame, name: string): PresetShelves {
  const shelf = shelfOf(shelves, game);
  return { ...shelves, [game]: { last: shelf.last, saved: shelf.saved.filter((entry) => foldName(entry.name) !== foldName(name)) } };
}

export function withLast(shelves: PresetShelves, game: LobbyGame, options: Record<string, unknown>, at: number): PresetShelves {
  if (JSON.stringify(options).length > PRESET_BYTES_MAX) {
    return shelves;
  }
  const shelf = shelfOf(shelves, game);
  return { ...shelves, [game]: { last: { name: LAST_PRESET_NAME, options, at }, saved: shelf.saved } };
}

export function lobbyPresetsKey(userId: string): string {
  return `rcord.lobby.presets.${userId}`;
}

export function packCategories(
  pack: PetitBacPack,
  bank: ReadonlyArray<{ id: string; name: string }>,
  current: readonly string[],
  fold: (text: string) => string,
): string[] {
  switch (pack) {
    case "classic":
    case "pop": {
      const wanted = PETITBAC_PACK_IDS[pack];
      return wanted.map((id) => bank.find((entry) => entry.id === id)?.name).filter((name): name is string => name !== undefined);
    }
    case "complete":
      return bank.map((entry) => entry.name);
    case "all": {
      const known = new Set(current.map(fold));
      return [...current, ...bank.map((entry) => entry.name).filter((name) => !known.has(fold(name)))];
    }
    case "none":
      return [];
  }
}

export function activePack(
  bank: ReadonlyArray<{ id: string; name: string }>,
  current: readonly string[],
  fold: (text: string) => string,
): PetitBacPack | null {
  const keys = current.map(fold);
  for (const pack of ["classic", "pop", "complete"] as const) {
    const names = packCategories(pack, bank, current, fold).map(fold);
    if (names.length === keys.length && names.every((name, index) => name === keys[index])) {
      return pack;
    }
  }
  return current.length === 0 ? "none" : null;
}

export function reorder<T>(items: readonly T[], from: number, to: number): T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) {
    return [...items];
  }
  const next = [...items];
  const [moved] = next.splice(from, 1);
  if (moved !== undefined) {
    next.splice(to, 0, moved);
  }
  return next;
}

export function aboutMinutes(seconds: number): string {
  const minutes = Math.max(1, Math.round(seconds / 60));
  return `≈ ${minutes} min`;
}

export function playersBadge(min: number, max: number): string {
  if (min === max) {
    return `${max} joueur${max > 1 ? "s" : ""}`;
  }
  return `${min} à ${max} joueurs`;
}

export function countLabel(count: number, singular: string, plural: string): string {
  return `${count} ${count > 1 ? plural : singular}`;
}

export type Box = { left: number; top: number; right: number; bottom: number };

export function dropTarget(boxes: readonly (Box | null)[], x: number, y: number): number | null {
  let nearest: number | null = null;
  let best = Number.POSITIVE_INFINITY;
  for (const [index, box] of boxes.entries()) {
    if (box === null) {
      continue;
    }
    if (x >= box.left && x <= box.right && y >= box.top && y <= box.bottom) {
      return index;
    }
    const dx = x - (box.left + box.right) / 2;
    const dy = y - (box.top + box.bottom) / 2;
    const distance = dx * dx + dy * dy;
    if (distance < best) {
      best = distance;
      nearest = index;
    }
  }
  return nearest;
}
