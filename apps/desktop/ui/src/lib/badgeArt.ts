import type { BadgeTier, ProfileBadge, RankedBadge, RankedKind } from "./profileView";

export type MedalTone =
  | "bronze"
  | "silver"
  | "gold"
  | "platinum"
  | "violet"
  | "indigo"
  | "emerald"
  | "teal"
  | "sky"
  | "slate"
  | "accent";

export type MedalShape = "hex" | "round";

export type MedalGlyph = { fill: readonly string[]; stroke: readonly string[]; cut: readonly string[] };

export type Medal = {
  key: string;
  shape: MedalShape;
  tone: MedalTone;
  glyph: MedalGlyph;
  pips: number;
};

export const MEDAL_SIZES = [16, 18, 22, 32] as const;

export type MedalSize = (typeof MEDAL_SIZES)[number];

export const DETAILED_FROM: MedalSize = 22;

const NONE: readonly string[] = [];

function glyph(fill: readonly string[], stroke: readonly string[] = NONE, cut: readonly string[] = NONE): MedalGlyph {
  return { fill, stroke, cut };
}

const GLYPHS = {
  crown: glyph(["M5.5 17h13l1.2-9.5-4.7 3.6L12 5.5l-3 5.6-4.7-3.6z"]),
  server: glyph(["M6 5.5h12v5.25H6z", "M6 13.25h12v5.25H6z"], NONE, ["M8.75 8.1h.01", "M8.75 15.9h.01"]),
  shield: glyph(["M12 4.75l6.75 2.5v4.6c0 3.9-2.8 6.4-6.75 7.65-3.95-1.25-6.75-3.75-6.75-7.65v-4.6z"], NONE, ["M9.2 12.1l2 2 3.6-3.9"]),
  code: glyph(NONE, ["M9 7.5 4.75 12 9 16.5", "M15 7.5l4.25 4.5L15 16.5", "M13.25 6.25l-2.5 11.5"]),
  flag: glyph(["M8 5h10l-2.4 3.75L18 12.5H8z"], ["M8 5v14"]),
  check: glyph(NONE, ["M7 12.5l3.3 3.3L17.25 8.5"]),
  robot: glyph(["M6.5 9h11v8.5h-11z"], ["M12 5.75V9"], ["M9.75 13.1h.01", "M14.25 13.1h.01"]),
  spark: glyph(["M12 4.5l2 5.5 5.5 2-5.5 2-2 5.5-2-5.5-5.5-2 5.5-2z"]),
  clock: glyph(NONE, ["M5.5 12a6.5 6.5 0 1 0 13 0 6.5 6.5 0 1 0-13 0z", "M12 8.25V12l2.6 1.6"]),
  mic: glyph(["M12 4.5a2.75 2.75 0 0 0-2.75 2.75v4.25a2.75 2.75 0 0 0 5.5 0V7.25A2.75 2.75 0 0 0 12 4.5z"], ["M7 11.25a5 5 0 0 0 10 0", "M12 16.25v3"]),
  live: glyph(["M10.25 9.25v5.5l4.5-2.75z"], ["M4.75 6.5h14.5v11H4.75z"]),
  pad: glyph(NONE, ["M7.5 8h9a3.25 3.25 0 0 1 3.1 4.2l-1 3.3a2.2 2.2 0 0 1-3.7.9L13.4 15h-2.8l-1.5 1.4a2.2 2.2 0 0 1-3.7-.9l-1-3.3A3.25 3.25 0 0 1 7.5 8z", "M8.75 10.5v2.5", "M7.5 11.75H10"], ["M15.75 11.25h.01"]),
  trophy: glyph(["M8 4.75h8v5a4 4 0 0 1-8 0z", "M10.25 17h3.5v2.5h-3.5z"], ["M8 6.5H5.75a2.6 2.6 0 0 0 2.6 3.4", "M16 6.5h2.25a2.6 2.6 0 0 1-2.6 3.4", "M12 13.75V17", "M8.75 19.5h6.5"]),
} as const satisfies Record<string, MedalGlyph>;

type GlyphName = keyof typeof GLYPHS;

const ROLE_ART: Readonly<Record<ProfileBadge, { tone: MedalTone; glyph: GlyphName }>> = {
  system: { tone: "indigo", glyph: "spark" },
  official: { tone: "accent", glyph: "check" },
  bot: { tone: "slate", glyph: "robot" },
  founder: { tone: "violet", glyph: "crown" },
  instance_admin: { tone: "indigo", glyph: "server" },
  guild_moderator: { tone: "emerald", glyph: "shield" },
  active_developer: { tone: "teal", glyph: "code" },
  pioneer: { tone: "sky", glyph: "flag" },
  long_time_member: { tone: "bronze", glyph: "clock" },
};

const RANKED_GLYPHS: Readonly<Record<RankedKind, GlyphName>> = {
  seniority: "clock",
  voice_hours: "mic",
  stream_hours: "live",
  game_hours: "pad",
  game_wins: "trophy",
};

const TIER_ORDER: readonly BadgeTier[] = ["bronze", "silver", "gold", "platinum"];

export function roleMedal(badge: ProfileBadge): Medal {
  const art = ROLE_ART[badge];
  return { key: badge, shape: "hex", tone: art.tone, glyph: GLYPHS[art.glyph], pips: 0 };
}

export function rankedMedal(badge: RankedBadge): Medal {
  return {
    key: `${badge.kind}:${badge.tier}`,
    shape: "round",
    tone: badge.tier,
    glyph: GLYPHS[RANKED_GLYPHS[badge.kind]],
    pips: TIER_ORDER.indexOf(badge.tier) + 1,
  };
}

const CENTRE = 16;

function polygon(points: readonly (readonly [number, number])[]): string {
  return `${points.map(([x, y], index) => `${index === 0 ? "M" : "L"}${x.toFixed(2)} ${y.toFixed(2)}`).join("")}z`;
}

export function medalOutline(shape: MedalShape, radius: number): string {
  if (shape === "round") {
    return `M${CENTRE - radius} ${CENTRE}a${radius} ${radius} 0 1 0 ${2 * radius} 0a${radius} ${radius} 0 1 0 ${-2 * radius} 0z`;
  }
  return polygon(
    [-90, -30, 30, 90, 150, 210].map((degrees) => {
      const angle = (degrees * Math.PI) / 180;
      return [CENTRE + radius * Math.cos(angle), CENTRE + radius * Math.sin(angle)] as const;
    }),
  );
}

export function pipCentres(count: number): number[] {
  const gap = 3.4;
  return Array.from({ length: count }, (_, index) => CENTRE + (index - (count - 1) / 2) * gap);
}

export function glyphTransform(detailed: boolean, pips: number): string {
  const scale = detailed ? 0.74 : 0.86;
  const span = 24 * scale;
  const offset = (32 - span) / 2;
  const lift = detailed && pips > 0 ? 1.6 : 0;
  return `translate(${offset.toFixed(2)} ${(offset - lift).toFixed(2)}) scale(${scale})`;
}
