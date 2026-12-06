import { writable } from "svelte/store";

export type BoardTheme = "green" | "wood" | "slate";

export type ChessPrefs = {
  theme: BoardTheme;
  coordinates: boolean;
  legalMoves: boolean;
  figurines: boolean;
  autoQueen: boolean;
  premoves: boolean;
};

export const BOARD_THEMES: ReadonlyArray<{ value: BoardTheme; label: string }> = [
  { value: "green", label: "Classique vert" },
  { value: "wood", label: "Bois" },
  { value: "slate", label: "Ardoise" },
];

export const DEFAULT_CHESS_PREFS: ChessPrefs = {
  theme: "green",
  coordinates: true,
  legalMoves: true,
  figurines: true,
  autoQueen: false,
  premoves: true,
};

const PREFS_KEY = "rcord.chess.prefs";

export function readChessPrefs(raw: string | null): ChessPrefs {
  if (raw === null) {
    return { ...DEFAULT_CHESS_PREFS };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { ...DEFAULT_CHESS_PREFS };
  }
  const stored = typeof parsed === "object" && parsed !== null ? (parsed as Partial<Record<keyof ChessPrefs, unknown>>) : {};
  const flag = (key: Exclude<keyof ChessPrefs, "theme">): boolean =>
    typeof stored[key] === "boolean" ? (stored[key] as boolean) : DEFAULT_CHESS_PREFS[key];
  const theme = BOARD_THEMES.find((entry) => entry.value === stored.theme)?.value ?? DEFAULT_CHESS_PREFS.theme;
  return {
    theme,
    coordinates: flag("coordinates"),
    legalMoves: flag("legalMoves"),
    figurines: flag("figurines"),
    autoQueen: flag("autoQueen"),
    premoves: flag("premoves"),
  };
}

function load(): ChessPrefs {
  try {
    return readChessPrefs(typeof localStorage === "undefined" ? null : localStorage.getItem(PREFS_KEY));
  } catch {
    return { ...DEFAULT_CHESS_PREFS };
  }
}

export const chessPrefs = writable<ChessPrefs>(load());

export function updateChessPrefs(patch: Partial<ChessPrefs>): void {
  chessPrefs.update((current) => {
    const next = { ...current, ...patch };
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify(next));
    } catch {
      return next;
    }
    return next;
  });
}
