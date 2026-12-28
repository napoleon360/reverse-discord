import type { BadgeTier, ProfileBadge, RankedBadge, RankedKind } from "./profileView";

export type BadgeTone =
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

export type BadgeShape = {
  body: readonly string[];
  shade: readonly string[];
  shine: readonly string[];
  ink: readonly string[];
  line: readonly string[];
};

export type BadgeArt = {
  key: string;
  tone: BadgeTone;
  shape: BadgeShape;
  pips: number;
};

export const BADGE_SIZES = [20, 22, 28, 32] as const;

export type BadgeSize = (typeof BADGE_SIZES)[number];

export const BADGE_VIEWBOX = 24;

export const PIP_Y = 20.9;

export const PIP_RADIUS = 1;

const PIP_GAP = 3.2;

function n(value: number): string {
  return String(Math.round(value * 100) / 100);
}

function circle(cx: number, cy: number, r: number): string {
  return `M${n(cx - r)} ${n(cy)}a${n(r)} ${n(r)} 0 1 0 ${n(2 * r)} 0a${n(r)} ${n(r)} 0 1 0 ${n(-2 * r)} 0z`;
}

function roundRect(x: number, y: number, w: number, h: number, r: number): string {
  return `M${n(x + r)} ${n(y)}H${n(x + w - r)}Q${n(x + w)} ${n(y)} ${n(x + w)} ${n(y + r)}V${n(y + h - r)}Q${n(x + w)} ${n(y + h)} ${n(x + w - r)} ${n(y + h)}H${n(x + r)}Q${n(x)} ${n(y + h)} ${n(x)} ${n(y + h - r)}V${n(y + r)}Q${n(x)} ${n(y)} ${n(x + r)} ${n(y)}z`;
}

function radial(points: number, outer: number, inner: number, cx: number, cy: number, turn: number): string {
  const corners: string[] = [];
  for (let index = 0; index < points * 2; index += 1) {
    const radius = index % 2 === 0 ? outer : inner;
    const angle = ((index * 180) / points + turn) * (Math.PI / 180);
    corners.push(`${index === 0 ? "M" : "L"}${n(cx + radius * Math.cos(angle))} ${n(cy + radius * Math.sin(angle))}`);
  }
  return `${corners.join("")}z`;
}

function gear(teeth: number, outer: number, inner: number, cx: number, cy: number): string {
  const corners: string[] = [];
  const step = 360 / teeth;
  for (let index = 0; index < teeth; index += 1) {
    const base = index * step - 90;
    const angles: Array<[number, number]> = [
      [base - step * 0.3, inner],
      [base - step * 0.17, outer],
      [base + step * 0.17, outer],
      [base + step * 0.3, inner],
    ];
    for (const [degrees, radius] of angles) {
      const angle = (degrees * Math.PI) / 180;
      corners.push(`${corners.length === 0 ? "M" : "L"}${n(cx + radius * Math.cos(angle))} ${n(cy + radius * Math.sin(angle))}`);
    }
  }
  return `${corners.join("")}z`;
}

function shape(parts: Partial<BadgeShape> & Pick<BadgeShape, "body">): BadgeShape {
  return { shade: [], shine: [], ink: [], line: [], ...parts };
}

const PEDESTAL = roundRect(3.6, 19.2, 16.8, 3.4, 1.7);

const SHAPES = {
  crown: shape({
    body: [
      "M2.4 8.6L7.3 12.3L12 4.4L16.7 12.3L21.6 8.6L19.5 18H4.5z",
      roundRect(3.4, 18.9, 17.2, 3.4, 1.2),
      circle(12, 3.2, 1.8),
      circle(2.6, 7.4, 1.5),
      circle(21.4, 7.4, 1.5),
    ],
    shade: ["M12 4.4L16.7 12.3L21.6 8.6L19.5 18H12z"],
    shine: ["M5 11.2L7.1 12.9L6.6 16.6H5.6z"],
    ink: [circle(8, 20.6, 0.95), circle(12, 20.6, 1.1), circle(16, 20.6, 0.95)],
  }),
  gear: shape({
    body: [gear(8, 10.9, 8.2, 12, 12)],
    shade: ["M12 12L22.9 12L21.2 17.6L17.6 21.2L12 22.9z"],
    ink: [circle(12, 12, 3.6)],
  }),
  shield: shape({
    body: ["M12 1.6L20.8 4.7V11.4C20.8 16.8 17 20.5 12 22.4C7 20.5 3.2 16.8 3.2 11.4V4.7z"],
    shade: ["M12 1.6L20.8 4.7V11.4C20.8 16.8 17 20.5 12 22.4z"],
    shine: ["M5.4 6.2L11 4.2V5.9L7 7.4V10.8H5.4z"],
    line: ["M7.8 12.1L10.8 15.1L16.4 9.3"],
  }),
  tag: shape({
    body: [roundRect(1.6, 4.2, 20.8, 15.6, 3.6)],
    shade: ["M1.6 12H22.4V16.2Q22.4 19.8 18.8 19.8H5.2Q1.6 19.8 1.6 16.2z"],
    shine: [roundRect(4.2, 5.6, 15.6, 1.6, 0.8)],
    line: ["M8.4 8.4L4.9 12L8.4 15.6", "M15.6 8.4L19.1 12L15.6 15.6", "M13.4 7.6L10.6 16.4"],
  }),
  flag: shape({
    body: [
      roundRect(3.2, 1.6, 2.4, 20.2, 1.2),
      "M6.2 2.8C9.6 1.4 12.4 4.6 15.8 3.4C17.8 2.7 19.6 2.4 21.6 3V13.6C19.6 13 17.8 13.3 15.8 14C12.4 15.2 9.6 12 6.2 13.4z",
      roundRect(1.8, 20.4, 5.2, 2, 1),
    ],
    shade: ["M6.2 9.2C9.6 7.8 12.4 11 15.8 9.8C17.8 9.1 19.6 8.8 21.6 9.4V13.6C19.6 13 17.8 13.3 15.8 14C12.4 15.2 9.6 12 6.2 13.4z"],
    ink: [radial(5, 2.9, 1.25, 13.4, 8.2, -90)],
  }),
  robot: shape({
    body: [
      roundRect(3.4, 7.2, 17.2, 13.8, 3.6),
      roundRect(11.1, 3.4, 1.8, 4.6, 0.9),
      circle(12, 2.9, 1.7),
      roundRect(1.4, 11, 2.6, 6, 1.1),
      roundRect(20, 11, 2.6, 6, 1.1),
    ],
    shade: ["M3.4 14.2H20.6V17.4Q20.6 21 17 21H7Q3.4 21 3.4 17.4z"],
    ink: [circle(8.6, 12.4, 1.9), circle(15.4, 12.4, 1.9), roundRect(8.4, 16.3, 7.2, 1.8, 0.9)],
  }),
  rosette: shape({
    body: [radial(12, 11, 8.9, 12, 12, -90)],
    shade: ["M24 3L3 24H24z"],
    shine: ["M6.2 8.4C7.4 6.4 9.4 5.1 11.6 4.8L11.8 6.4C10 6.7 8.6 7.7 7.6 9.2z"],
    line: ["M7.6 12.3L10.6 15.3L16.6 9.1"],
  }),
  spark: shape({
    body: [
      "M12 1.4C12.9 7.6 16.4 11.1 22.6 12C16.4 12.9 12.9 16.4 12 22.6C11.1 16.4 7.6 12.9 1.4 12C7.6 11.1 11.1 7.6 12 1.4z",
      "M18.8 1.8C19.1 3.9 19.9 4.7 22 5C19.9 5.3 19.1 6.1 18.8 8.2C18.5 6.1 17.7 5.3 15.6 5C17.7 4.7 18.5 3.9 18.8 1.8z",
    ],
    shade: ["M12 12H22.6C16.4 12.9 12.9 16.4 12 22.6z"],
    shine: ["M11.2 6.6C11.5 8.4 11.1 9.8 10.1 10.8C9.6 10.2 10.4 8.6 11.2 6.6z"],
  }),
  hourglass: shape({
    body: [
      roundRect(4, 1.6, 16, 2.6, 1.3),
      roundRect(4, 19.8, 16, 2.6, 1.3),
      "M5.6 4.2H18.4C18.4 8.6 15.4 10.2 13.4 12C15.4 13.8 18.4 15.4 18.4 19.8H5.6C5.6 15.4 8.6 13.8 10.6 12C8.6 10.2 5.6 8.6 5.6 4.2z",
    ],
    shade: ["M12 4.2H18.4C18.4 8.6 15.4 10.2 13.4 12C15.4 13.8 18.4 15.4 18.4 19.8H12z"],
    ink: ["M8.2 6.2H15.8C15.2 8.2 13.4 9.4 12 10.6C10.6 9.4 8.8 8.2 8.2 6.2z", "M12 15C13.6 15.8 15.6 16.8 16 18.4H8C8.4 16.8 10.4 15.8 12 15z"],
  }),
  clock: shape({
    body: [circle(12, 10.2, 8.4), PEDESTAL],
    shade: ["M12 1.8A8.4 8.4 0 0 1 12 18.6z"],
    shine: ["M6.4 6.8C7.4 5.2 9 4.1 10.9 3.8L11.1 5.4C9.7 5.7 8.5 6.5 7.7 7.7z"],
    line: ["M12 5.6V10.4L15.2 12.4"],
  }),
  mic: shape({
    body: [
      roundRect(8, 1.4, 8, 11.6, 4),
      "M4.4 9H6.4C6.4 12.6 8.8 14.8 12 14.8C15.2 14.8 17.6 12.6 17.6 9H19.6C19.6 13.4 16.6 16.4 13 16.8V18.6H11V16.8C7.4 16.4 4.4 13.4 4.4 9z",
      PEDESTAL,
    ],
    shade: ["M12 1.4H12Q16 1.4 16 5.4V9Q16 13 12 13z"],
    line: ["M10.2 5.2H13.8", "M10.2 7.6H13.8", "M10.2 10H13.8"],
  }),
  screen: shape({
    body: [roundRect(1.6, 2, 20.8, 13.8, 2.4), "M9.8 15.6H14.2L15 18.6H9z", PEDESTAL],
    shade: ["M1.6 9H22.4V13.4Q22.4 15.8 20 15.8H4Q1.6 15.8 1.6 13.4z"],
    ink: ["M9.8 5.6L15.6 8.9L9.8 12.2z", circle(18.8, 5, 1.2)],
  }),
  pad: shape({
    body: [
      "M7.1 4.4H16.9C19.9 4.4 21.6 6.4 22.1 9.4L22.6 12.6C23 15 21.4 16.6 19.4 15.8C18.4 15.4 17.6 14.4 16.8 13.4H7.2C6.4 14.4 5.6 15.4 4.6 15.8C2.6 16.6 1 15 1.4 12.6L1.9 9.4C2.4 6.4 4.1 4.4 7.1 4.4z",
      PEDESTAL,
    ],
    shade: ["M1.6 10.4H22.4L22.6 12.6C23 15 21.4 16.6 19.4 15.8C18.4 15.4 17.6 14.4 16.8 13.4H7.2C6.4 14.4 5.6 15.4 4.6 15.8C2.6 16.6 1 15 1.4 12.6z"],
    ink: [circle(16.4, 7.9, 1.15), circle(18.7, 10.1, 1.15)],
    line: ["M6.3 7.2V11.4", "M4.2 9.3H8.4"],
  }),
  trophy: shape({
    body: [
      "M6 1.6H18V7.4C18 11.2 15.4 13.8 12 13.8C8.6 13.8 6 11.2 6 7.4z",
      "M6 3.2H3.2Q2 3.2 2 4.4V5.6C2 8.4 3.8 10.4 6.4 10.8L6.8 9.2C4.8 8.8 3.8 7.4 3.8 5.4V5H6z",
      "M18 3.2H20.8Q22 3.2 22 4.4V5.6C22 8.4 20.2 10.4 17.6 10.8L17.2 9.2C19.2 8.8 20.2 7.4 20.2 5.4V5H18z",
      "M10.8 13.6H13.2V16.2H10.8z",
      roundRect(7.4, 15.9, 9.2, 2.6, 1),
      PEDESTAL,
    ],
    shade: ["M12 1.6H18V7.4C18 11.2 15.4 13.8 12 13.8z"],
    ink: [radial(5, 3, 1.3, 12, 7.2, -90)],
  }),
  heart: shape({
    body: ["M12 22C5.6 17.4 1.6 13.4 1.6 8.4C1.6 4.8 4.2 2.4 7.2 2.4C9.2 2.4 11 3.4 12 5.2C13 3.4 14.8 2.4 16.8 2.4C19.8 2.4 22.4 4.8 22.4 8.4C22.4 13.4 18.4 17.4 12 22z"],
    shade: ["M12 5.2C13 3.4 14.8 2.4 16.8 2.4C19.8 2.4 22.4 4.8 22.4 8.4C22.4 13.4 18.4 17.4 12 22z"],
    line: ["M8 11.6L12 7.8L16 11.6", "M12 8.4V16"],
  }),
} as const satisfies Record<string, BadgeShape>;

type ShapeName = keyof typeof SHAPES;

const ROLE_ART: Readonly<Record<ProfileBadge, { tone: BadgeTone; shape: ShapeName }>> = {
  system: { tone: "indigo", shape: "spark" },
  official: { tone: "accent", shape: "rosette" },
  bot: { tone: "slate", shape: "robot" },
  founder: { tone: "gold", shape: "crown" },
  instance_admin: { tone: "violet", shape: "gear" },
  guild_moderator: { tone: "emerald", shape: "shield" },
  active_developer: { tone: "teal", shape: "tag" },
  pioneer: { tone: "sky", shape: "flag" },
  long_time_member: { tone: "bronze", shape: "hourglass" },
  guild_supporter: { tone: "violet", shape: "heart" },
};

const RANKED_SHAPES: Readonly<Record<RankedKind, ShapeName>> = {
  seniority: "clock",
  voice_hours: "mic",
  stream_hours: "screen",
  game_hours: "pad",
  game_wins: "trophy",
};

const TIER_ORDER: readonly BadgeTier[] = ["bronze", "silver", "gold", "platinum"];

export function roleArt(badge: ProfileBadge): BadgeArt {
  const art = ROLE_ART[badge];
  return { key: badge, tone: art.tone, shape: SHAPES[art.shape], pips: 0 };
}

export function rankedArt(badge: RankedBadge): BadgeArt {
  return {
    key: `${badge.kind}:${badge.tier}`,
    tone: badge.tier,
    shape: SHAPES[RANKED_SHAPES[badge.kind]],
    pips: TIER_ORDER.indexOf(badge.tier) + 1,
  };
}

export function pipCentres(count: number): number[] {
  return Array.from({ length: count }, (_, index) => BADGE_VIEWBOX / 2 + (index - (count - 1) / 2) * PIP_GAP);
}

export function allShapes(): readonly BadgeShape[] {
  return Object.values(SHAPES);
}
