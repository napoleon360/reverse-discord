import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { DETAILED_FROM, MEDAL_SIZES, glyphTransform, medalOutline, pipCentres, rankedMedal, roleMedal } from "../src/lib/badgeArt.ts";
import { GAME_ICONS, gameIconOf } from "../src/lib/gameIcons.ts";
import { ICONS, SLASH } from "../src/lib/icons.ts";
import {
  BADGE_HINTS,
  BADGE_LABELS,
  RANKED_LABELS,
  RANKED_STEPS,
  TIER_LABELS,
  rankedHint,
  rankedName,
  readDetails,
  shownBadges,
} from "../src/lib/profileView.ts";
import type { ProfileBadge, RankedBadge } from "../src/lib/profileView.ts";

const SRC = join(import.meta.dirname, "..", "src");

function source(relative: string): string {
  return readFileSync(join(SRC, relative), "utf8");
}

function pathPoints(d: string): Array<[number, number]> {
  const tokens = d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/g) ?? [];
  const points: Array<[number, number]> = [];
  let x = 0;
  let y = 0;
  let startX = 0;
  let startY = 0;
  let command = "";
  let index = 0;
  const number = () => Number(tokens[index++]);
  while (index < tokens.length) {
    if (/[a-zA-Z]/.test(tokens[index])) {
      command = tokens[index++];
      if (command === "z" || command === "Z") {
        x = startX;
        y = startY;
        continue;
      }
    }
    const relative = command === command.toLowerCase();
    const ox = relative ? x : 0;
    const oy = relative ? y : 0;
    switch (command.toLowerCase()) {
      case "m":
      case "l": {
        x = ox + number();
        y = oy + number();
        if (command.toLowerCase() === "m") {
          startX = x;
          startY = y;
          command = relative ? "l" : "L";
        }
        break;
      }
      case "h":
        x = ox + number();
        break;
      case "v":
        y = oy + number();
        break;
      case "c":
        points.push([ox + number(), oy + number()], [ox + number(), oy + number()]);
        x = ox + number();
        y = oy + number();
        break;
      case "s":
      case "q":
        points.push([ox + number(), oy + number()]);
        x = ox + number();
        y = oy + number();
        break;
      case "a": {
        const radius = Math.max(Math.abs(number()), Math.abs(number()));
        number();
        number();
        number();
        const ex = ox + number();
        const ey = oy + number();
        const cx = (x + ex) / 2;
        const cy = (y + ey) / 2;
        points.push([cx - radius, cy], [cx + radius, cy], [cx, cy - radius], [cx, cy + radius]);
        x = ex;
        y = ey;
        break;
      }
      default:
        throw new Error(`commande ${command}`);
    }
    points.push([x, y]);
  }
  return points;
}

function inside(outlines: readonly string[], low: number, high: number, label: string): void {
  for (const outline of outlines) {
    for (const [px, py] of pathPoints(outline)) {
      assert.ok(px >= low && px <= high && py >= low && py <= high, `${label}: ${px.toFixed(2)}, ${py.toFixed(2)} in ${outline}`);
    }
  }
}

const GAMES = ["connect4", "chess", "sketch", "trivia", "poker", "codenames", "gartic", "petitbac"] as const;

test("every mini-game has its own icon on the 24-unit grid, plus trophy, spectator and rulebook", () => {
  for (const game of GAMES) {
    assert.equal(gameIconOf(`rcord:${game}`), game);
  }
  assert.equal(gameIconOf("rcord:whiteboard"), null);
  for (const extra of ["trophy", "spectator", "rulebook"] as const) {
    assert.ok(GAME_ICONS[extra].length > 0, extra);
  }
  for (const shared of ["bot", "hourglass", "replay", "hand", "rocket", "soundboard", "skip-back", "skip-forward"] as const) {
    assert.ok(ICONS[shared].length > 0, shared);
  }
  const drawings = new Set<string>();
  for (const [name, outlines] of Object.entries(GAME_ICONS)) {
    assert.ok(outlines.length > 0, name);
    inside(outlines, 0.99, 23.01, name);
    drawings.add(outlines.join("|"));
  }
  assert.equal(drawings.size, Object.keys(GAME_ICONS).length);
});

test("game screens show the rulebook, the robot, the hourglass and the rematch icons", () => {
  const uses: [string, RegExp][] = [
    ["components/activities/PokerSide.svelte", /<GameIcon name="rulebook"/],
    ["components/activities/GameRoom.svelte", /view\.bot\?\.seat === seat\}<span class="bot-mark"[^>]*><Icon name="bot"/],
    ["components/activities/PokerLobby.svelte", /<Icon name="bot"/],
    ["components/activities/CodenamesRoom.svelte", /<Icon name="bot"/],
    ["components/activities/CodenamesRoom.svelte", /<Icon name="hourglass"/],
    ["components/activities/GameResultCard.svelte", /<Icon name="replay"/],
  ];
  for (const [file, pattern] of uses) {
    assert.match(source(file), pattern, file);
  }
});

test("every cut state ends with the shared slash, drawn once, and actions keep their own shape", () => {
  const cut = Object.entries(ICONS).filter(([, outlines]) => (outlines as readonly string[]).includes(SLASH));
  const names = cut.map(([name]) => name).sort();
  assert.deepEqual(names, ["bell-off", "camera-off", "eye-off", "headphones-off", "mic-off", "volume-off"]);
  for (const [name, outlines] of cut) {
    const list = outlines as readonly string[];
    assert.equal(list.indexOf(SLASH), list.length - 1, name);
    assert.equal(list.filter((outline) => outline === SLASH).length, 1, name);
    assert.ok(list.length > 1, name);
  }
  assert.ok(!(ICONS["screen-off"] as readonly string[]).includes(SLASH));
  assert.ok(!(ICONS["phone-off"] as readonly string[]).includes(SLASH));
  const icon = source("components/Icon.svelte");
  assert.match(icon, /<mask id=\{gap\}/);
  assert.match(icon, /stroke-width: calc\(var\(--rcord-icon-stroke\) \* 2\.7\)/);
  assert.match(icon, /\.duo \.closed/);
  const theme = source("theme.css");
  assert.match(theme, /--rcord-icon-stroke: 1\.85;/);
  assert.match(theme, /--rcord-icon-stroke: 2;/);
});

test("the dock and the chess toolbar no longer draw their own pictograms", () => {
  assert.doesNotMatch(source("components/VoiceDock.svelte"), /snippet glyph|stroke-width="1\.75"/);
  const chess = source("components/activities/ChessBoard.svelte");
  assert.equal((chess.match(/<svg/g) ?? []).length, 1);
  assert.match(chess, /<Icon name="skip-back"/);
});

test("ui pictograms come from the icon registry instead of emoji or arrows", () => {
  const checks: Array<[string, RegExp]> = [
    ["components/StageView.svelte", /✋/],
    ["components/VoiceActivities.svelte", /✋/],
    ["components/Soundboard.svelte", /🔊/],
    ["components/StreamViewer.svelte", /🔊/],
    ["components/VoiceParticipants.svelte", /🔊/],
    ["components/settings/CustomKeybinds.svelte", /🔊/],
    ["components/BotInvite.svelte", /✓/],
    ["components/AppMessageParts.svelte", /↳/],
    ["components/SlashMenu.svelte", /↳/],
    ["components/ProfileConnections.svelte", /↗/],
    ["components/settings/CustomCssSettings.svelte", />[↑↓]</],
  ];
  for (const [file, pattern] of checks) {
    assert.doesNotMatch(source(file), pattern, file);
  }
});

test("applications wear the same APP tag everywhere", () => {
  const files = readdirSync(join(SRC, "components"), { recursive: true, withFileTypes: false })
    .map(String)
    .filter((file) => file.endsWith(".svelte"));
  let tagged = 0;
  for (const file of files) {
    const text = source(join("components", file));
    assert.doesNotMatch(text, />BOT<|\? "BOT"/, file);
    tagged += (text.match(/>APP<|\? "APP"/g) ?? []).length;
  }
  assert.ok(tagged >= 8, String(tagged));
});

test("presence pastilles change shape with the status, not only colour", () => {
  const theme = source("theme.css");
  for (const rule of [".rcord-presence.idle::after", ".rcord-presence.dnd::after", ".rcord-presence:is(.offline, .invisible)::after"]) {
    assert.ok(theme.includes(rule), rule);
  }
  for (const file of ["MemberList", "DmView", "MemberPopout", "FullProfileModal", "UserBar"]) {
    const text = source(`components/${file}.svelte`);
    assert.match(text, /rcord-presence/, file);
    assert.match(text, /--presence-cutout: var\(/, file);
  }
  assert.match(source("components/VoiceInvitePicker.svelte"), /box-shadow: inset 0 0 0 2px var\(--rcord-status-offline\)/);
});

const ROLE_BADGES = Object.keys(BADGE_LABELS) as ProfileBadge[];

test("every role badge has a name, a way to earn it and its own medallion", () => {
  assert.deepEqual(ROLE_BADGES, [
    "system",
    "official",
    "bot",
    "founder",
    "instance_admin",
    "guild_moderator",
    "active_developer",
    "pioneer",
    "long_time_member",
  ]);
  const looks = new Set<string>();
  for (const badge of ROLE_BADGES) {
    assert.ok(BADGE_HINTS[badge].endsWith("."), badge);
    const medal = roleMedal(badge);
    assert.equal(medal.shape, "hex");
    assert.equal(medal.pips, 0);
    assert.ok(medal.glyph.fill.length + medal.glyph.stroke.length > 0, badge);
    inside([...medal.glyph.fill, ...medal.glyph.stroke, ...medal.glyph.cut], 2.5, 21.5, badge);
    looks.add(`${medal.tone}:${medal.glyph.fill.join()}${medal.glyph.stroke.join()}`);
  }
  assert.equal(looks.size, ROLE_BADGES.length);
});

test("ranked medallions grade bronze to platinum with a pip per tier for colour-blind readers", () => {
  const tiers = ["bronze", "silver", "gold", "platinum"] as const;
  tiers.forEach((tier, index) => {
    const medal = rankedMedal({ kind: "voice_hours", tier, value: 1 });
    assert.equal(medal.tone, tier);
    assert.equal(medal.shape, "round");
    assert.equal(medal.pips, index + 1);
    const centres = pipCentres(medal.pips);
    assert.equal(centres.length, index + 1);
    assert.ok(Math.abs(centres.reduce((sum, x) => sum + x, 0) / centres.length - 16) < 1e-9);
  });
  assert.deepEqual(MEDAL_SIZES, [16, 18, 22, 32]);
  assert.equal(DETAILED_FROM, 22);
  for (const shape of ["hex", "round"] as const) {
    inside([medalOutline(shape, 14)], 1.9, 30.1, shape);
  }
  assert.match(glyphTransform(false, 0), /^translate\(5\.68 5\.68\) scale\(0\.86\)$/);
  assert.match(glyphTransform(true, 3), /^translate\(7\.12 5\.52\) scale\(0\.74\)$/);
  const kinds = Object.keys(RANKED_LABELS) as RankedBadge["kind"][];
  const glyphs = new Set(kinds.map((kind) => JSON.stringify(rankedMedal({ kind, tier: "gold", value: 1 }).glyph)));
  assert.equal(glyphs.size, kinds.length);
});

test("every medallion tone is painted from theme tokens", () => {
  const badge = source("components/RcordBadge.svelte");
  const theme = source("theme.css");
  const tones = new Set([
    ...ROLE_BADGES.map((entry) => roleMedal(entry).tone),
    ...(["bronze", "silver", "gold", "platinum"] as const).map((tier) => rankedMedal({ kind: "game_wins", tier, value: 1 }).tone),
  ]);
  for (const tone of tones) {
    assert.ok(badge.includes(`.tone-${tone} {`), tone);
    if (tone !== "accent") {
      assert.ok(theme.includes(`--rcord-medal-${tone}-hi:`), tone);
      assert.ok(theme.includes(`--rcord-medal-${tone}-lo:`), tone);
    }
  }
  assert.doesNotMatch(badge.split("<style>")[1], /#[0-9a-f]{3,6}\b/i);
  assert.match(badge, /use:tooltip=\{text\}/);
  assert.match(badge, /showTooltip\(event\.currentTarget, text, true\)/);
  assert.match(badge, /min-width: 24px/);
});

test("badge hints name the tier reached and the next one", () => {
  assert.equal(rankedName({ kind: "stream_hours", tier: "silver", value: 12 }), "Diffusion · Argent");
  assert.equal(
    rankedHint({ kind: "seniority", tier: "bronze", value: 91 }),
    "Compte créé il y a plus de 3 mois. Prochain palier, argent : 6 mois.",
  );
  assert.equal(
    rankedHint({ kind: "seniority", tier: "silver", value: 182 }),
    "Compte créé il y a plus de 6 mois. Prochain palier, or : 1 an.",
  );
  assert.equal(rankedHint({ kind: "seniority", tier: "platinum", value: 900 }), "Compte créé il y a plus de 2 ans. Palier le plus haut atteint.");
  assert.equal(
    rankedHint({ kind: "voice_hours", tier: "bronze", value: 1 }),
    "1 heure en vocal avec d’autres membres. Prochain palier, argent : 10 heures.",
  );
  assert.equal(
    rankedHint({ kind: "game_wins", tier: "gold", value: 1234 }),
    `${(1234).toLocaleString("fr-FR")} victoires en mini-jeux, sur les serveurs qui gardent leurs statistiques. Prochain palier, platine : 200 victoires.`,
  );
  for (const steps of Object.values(RANKED_STEPS)) {
    assert.equal(steps.length, Object.keys(TIER_LABELS).length);
    assert.ok(steps.every((step, index) => index === 0 || step > steps[index - 1]));
  }
});

test("profile details keep known badges, ranked medallions and the hide flag", () => {
  const details = readDetails({
    badges: ["founder", "long_time_member", "nitro", 3],
    ranked_badges: [
      { kind: "seniority", tier: "gold", value: 400 },
      { kind: "voice_hours", tier: "bronze", value: 2 },
      { kind: "voice_hours", tier: "diamond", value: 2 },
      { kind: "streak", tier: "gold", value: 2 },
      { kind: "game_wins", tier: "silver" },
    ],
    hide_activity_badges: true,
  });
  assert.ok(details !== null);
  assert.deepEqual(details.badges, ["founder", "long_time_member"]);
  assert.deepEqual(details.ranked_badges, [
    { kind: "seniority", tier: "gold", value: 400 },
    { kind: "voice_hours", tier: "bronze", value: 2 },
  ]);
  assert.equal(details.hide_activity_badges, true);
  assert.deepEqual(shownBadges(details.badges, details.ranked_badges), ["founder"]);
  assert.deepEqual(shownBadges(details.badges, []), ["founder", "long_time_member"]);
  const old = readDetails({ badges: ["bot"] });
  assert.ok(old !== null);
  assert.deepEqual(old.ranked_badges, []);
  assert.equal(old.hide_activity_badges, null);
});

test("the badge screens stay out of the initial bundle", () => {
  const app = source("App.svelte");
  assert.match(app, /import\("\.\/components\/GlobalLayers\.svelte"\)/);
  assert.match(source("components/GlobalLayers.svelte"), /import\("\.\/MemberPopout\.svelte"\)/);
  assert.match(source("components/ProfileLayer.svelte"), /import\("\.\/FullProfileModal\.svelte"\)/);
  for (const eager of ["App.svelte", "components/MemberList.svelte", "components/UserBar.svelte", "lib/store.ts"]) {
    assert.doesNotMatch(source(eager), /RcordBadge|badgeArt|gameIcons/, eager);
  }
});
