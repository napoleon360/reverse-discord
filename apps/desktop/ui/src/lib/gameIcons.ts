function circle(cx: number, cy: number, r: number): string {
  return `M${cx - r} ${cy}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0z`;
}

export const GAME_ICONS = {
  connect4: [
    "M3.5 4.5h17v13h-17z",
    "M6.5 17.5v3",
    "M17.5 17.5v3",
    circle(8.75, 8.25, 1.9),
    circle(15.25, 8.25, 1.9),
    circle(8.75, 13.75, 1.9),
    circle(15.25, 13.75, 1.9),
  ],
  chess: [
    "M6.5 20.5h11",
    "M8 17.5h8",
    "M8.5 17.5c-.4-3.3.2-6.6 1.8-9.4L11 4.5l1.9 1.9c2.6.4 4.6 2.2 5.4 4.6l-1.2 1.4-2.9-1-1.6 1.8c1 1.4 1.8 2.8 2 4.3",
    "M14 8.8h.01",
  ],
  sketch: [
    "M13.8 4.7l5.5 5.5-8.6 8.6H5.2v-5.5z",
    "M11.6 6.9l5.5 5.5",
    "M3.5 21c2.2-.9 3.6-.9 5.8 0s3.6.9 5.8 0",
  ],
  trivia: [
    "M4 4.5h16v11.5h-8.2l-4.3 4v-4H4z",
    "M9.8 8.4a2.3 2.3 0 1 1 3.3 2.1c-.7.3-1.1.9-1.1 1.6",
    "M12 13.9h.01",
  ],
  poker: [
    circle(12, 12, 8.5),
    circle(12, 12, 4.25),
    "M12 3.5v3.25",
    "M12 17.25v3.25",
    "M3.5 12h3.25",
    "M17.25 12h3.25",
  ],
  codenames: [
    "M5 3.5h14v17H5z",
    circle(12, 9.75, 2.5),
    "M8.25 17c.4-2.2 1.9-3.5 3.75-3.5s3.35 1.3 3.75 3.5",
  ],
  gartic: [
    "M12 6.5c-2.2-1.6-5.1-2.1-8.5-1.5v13.2c3.4-.6 6.3-.1 8.5 1.5 2.2-1.6 5.1-2.1 8.5-1.5V5c-3.4-.6-6.3-.1-8.5 1.5z",
    "M12 6.5v13.2",
    "M15 10.5l2.5-2.5",
    "M14.5 13.5l3.5-.2",
  ],
  petitbac: [
    "M4.5 3.5h15v17h-15z",
    "M4.5 9h15",
    "M4.5 14.75h15",
    "M10 3.5v17",
    "M6.4 7.4l.85-2.3.85 2.3",
    "M6.7 6.6h1.1",
  ],
  trophy: [
    "M8 4h8v5.5a4 4 0 0 1-8 0z",
    "M8 6H5.5a2.75 2.75 0 0 0 2.9 3.9",
    "M16 6h2.5a2.75 2.75 0 0 1-2.9 3.9",
    "M12 13.5v3.25",
    "M8.5 20.5h7",
    "M9.75 16.75h4.5v3.75h-4.5z",
  ],
  spectator: [
    circle(7, 15.5, 3.5),
    circle(17, 15.5, 3.5),
    "M10.5 15.5h3",
    "M4.2 13.4 6.5 6h3.25l.75 7",
    "M19.8 13.4 17.5 6h-3.25l-.75 7",
  ],
  rulebook: [
    "M6 3.5h9.5l3.5 3.5v13.5H6z",
    "M15.5 3.5V7H19",
    "M9.25 11h6.5",
    "M9.25 14.5h6.5",
    "M9.25 18h3.5",
  ],
} as const satisfies Record<string, readonly string[]>;

export type GameIconName = keyof typeof GAME_ICONS;

const BY_ACTIVITY: Readonly<Record<string, GameIconName>> = {
  "rcord:connect4": "connect4",
  "rcord:chess": "chess",
  "rcord:sketch": "sketch",
  "rcord:trivia": "trivia",
  "rcord:poker": "poker",
  "rcord:codenames": "codenames",
  "rcord:gartic": "gartic",
  "rcord:petitbac": "petitbac",
};

export function gameIconOf(activityId: string): GameIconName | null {
  return BY_ACTIVITY[activityId] ?? null;
}
