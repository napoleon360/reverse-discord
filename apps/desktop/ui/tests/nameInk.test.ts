import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { contrastOf } from "../src/lib/cosmeticIds.ts";
import type { NamePlace, Shade } from "../src/lib/nameShade.ts";
import { sharedModule } from "./support/render.ts";
import { READABLE_CONTRAST, accentTokens } from "../src/lib/accent.ts";
import { sourceFiles } from "./support/secretSweep.ts";
import { THEMES } from "./support/themes.ts";
import type { Theme } from "./support/themes.ts";

const { NAME_LAYERS, inkFrom, lowestContrast, readableInk, shadeOf } = await sharedModule<typeof import("../src/lib/nameShade.ts")>("lib/nameShade");
const { ROLE_SWATCHES } = await sharedModule<typeof import("../src/lib/roleColors.ts")>("lib/roleColors");
const sheet = readFileSync(new URL("../src/theme.css", import.meta.url), "utf8");
const PLACES = Object.keys(NAME_LAYERS) as NamePlace[];
const COLORS = [...ROLE_SWATCHES, 0x000001, 0xffffff, 0x808080];

function tokensOf(theme: Theme): Map<string, string> {
  const read = (selector: string): [string, string][] => {
    const start = sheet.indexOf(selector);
    assert.notEqual(start, -1, selector);
    const block = sheet.slice(sheet.indexOf("{", start) + 1, sheet.indexOf("}", start));
    return [...block.matchAll(/--rcord-([a-z-]+):\s*([^;]+);/g)].map((match) => [match[1], match[2].trim()]);
  };
  return new Map([
    ...read(':where(:root, :root[data-theme="dark"])'),
    ...(theme === "dark" ? [] : read(`:where(:root[data-theme="${theme}"])`)),
  ]);
}

function shades(tokens: ReadonlyMap<string, string>): (name: string) => Shade | null {
  return (name) => {
    const shade = shadeOf(tokens.get(name) ?? "");
    assert.ok(shade, `${name} is read in the theme`);
    return shade;
  };
}

function groundsOf(place: NamePlace, read: (name: string) => Shade | null): (readonly [number, number, number])[] {
  return NAME_LAYERS[place].map((layers) => {
    let ground: [number, number, number] = [0, 0, 0];
    for (const name of layers) {
      const [red, green, blue, alpha] = read(name) as Shade;
      ground = [red, green, blue].map((value, index) => Math.round(value * alpha + ground[index] * (1 - alpha))) as [number, number, number];
    }
    return ground;
  });
}

function hueOf(color: number): number | null {
  const [red, green, blue] = [(color >> 16) & 255, (color >> 8) & 255, color & 255];
  const [high, low] = [Math.max(red, green, blue), Math.min(red, green, blue)];
  if (high - low < 24) {
    return null;
  }
  const share = high === red ? (green - blue) / (high - low) : high === green ? 2 + (blue - red) / (high - low) : 4 + (red - green) / (high - low);
  return (share * 60 + 360) % 360;
}

const cssOf = (color: number): string => `#${color.toString(16).padStart(6, "0")}`;
const numberOf = (color: string | null): number => Number.parseInt((color ?? "").slice(1), 16);

test("a name in the colour of its role reaches 4.5 to 1 on every ground of the six themes, hovered, mentioned or not", () => {
  for (const theme of THEMES) {
    const read = shades(tokensOf(theme));
    const ink = inkFrom(read);
    for (const place of PLACES) {
      for (const color of COLORS) {
        const shown = numberOf(ink(cssOf(color), place));
        for (const ground of groundsOf(place, read)) {
          const behind = (ground[0] << 16) | (ground[1] << 8) | ground[2];
          const contrast = contrastOf(shown, behind);
          assert.ok(contrast >= READABLE_CONTRAST, `${theme}, ${place}: ${cssOf(color)} shown ${cssOf(shown)} on ${cssOf(behind)} reaches ${contrast.toFixed(2)}`);
        }
      }
    }
  }
});

test("a readable colour is left as it was chosen, and one that is not keeps its hue", () => {
  for (const theme of THEMES) {
    const read = shades(tokensOf(theme));
    const ink = inkFrom(read);
    let kept = 0;
    for (const place of PLACES) {
      const grounds = groundsOf(place, read);
      for (const color of COLORS) {
        const raw = [(color >> 16) & 255, (color >> 8) & 255, color & 255] as const;
        const shown = numberOf(ink(cssOf(color), place));
        if (lowestContrast(raw, grounds) >= READABLE_CONTRAST) {
          assert.equal(shown, color);
          kept += 1;
          continue;
        }
        const [before, after] = [hueOf(color), hueOf(shown)];
        if (before !== null && after !== null) {
          const gap = Math.abs(before - after);
          assert.ok(Math.min(gap, 360 - gap) < 8, `${theme}: ${cssOf(color)} became ${cssOf(shown)}`);
        }
      }
    }
    assert.ok(kept > 0, `${theme} leaves some colours alone`);
  }
});

test("a gradient or holographic name reaches 4.5 to 1 everywhere along its ramp, in the six themes", () => {
  const stopsIn = (paint: string | null): number[] => [...(paint ?? "").matchAll(/#[0-9a-f]{6}/g)].map((match) => numberOf(match[0]));
  const pairs = COLORS.flatMap((color, index) => [`${cssOf(color)} ${cssOf(COLORS[(index + 5) % COLORS.length])}`, `${cssOf(color)} sheen`]);
  for (const theme of THEMES) {
    const read = shades(tokensOf(theme));
    const ink = inkFrom(read);
    for (const place of PLACES) {
      const grounds = groundsOf(place, read).map((ground) => (ground[0] << 16) | (ground[1] << 8) | ground[2]);
      for (const paint of pairs) {
        const stops = stopsIn(ink(paint, place, true));
        assert.equal(stops.length, paint.endsWith("sheen") ? 7 : 3, paint);
        assert.equal(ink(paint, place), cssOf(stops[0]), "the plain colour is the first of the ramp");
        for (let index = 1; index < stops.length; index += 1) {
          for (let share = 0; share <= 1; share += 0.125) {
            const at = (shift: number): number => Math.round(((stops[index - 1] >> shift) & 255) * (1 - share) + ((stops[index] >> shift) & 255) * share);
            const shown = (at(16) << 16) | (at(8) << 8) | at(0);
            for (const ground of grounds) {
              assert.ok(contrastOf(shown, ground) >= READABLE_CONTRAST - 0.05, `${theme}, ${place}: ${paint} shows ${cssOf(shown)} on ${cssOf(ground)}`);
            }
          }
        }
      }
    }
  }
});

test("a plain role has no ramp, and an unreadable paint falls back to nothing", () => {
  const ink = inkFrom(shades(tokensOf("dark")));
  assert.equal(ink("#ff8800", "message", true), null);
  assert.equal(ink(null, "message", true), null);
  assert.equal(ink("var(--x) sheen", "message", true), null);
});

test("a custom theme or a chosen accent changes the ground, and the name follows it", () => {
  const custom = new Map([...tokensOf("dark"), ["surface-main", "rgb(250 246 230 / 1)"], ["bg-message-hover", "#efe9d2"], ["surface-sidebar", "#222"]]);
  const ink = inkFrom(shades(custom));
  const message = numberOf(ink("#ffeb3b", "message"));
  assert.ok(contrastOf(message, 0xfaf6e6) >= READABLE_CONTRAST, cssOf(message));
  assert.equal(ink("#ffeb3b", "list"), "#ffeb3b", "the dark list keeps the colour that the pale messages cannot show");
  for (const accent of [0x7c3aed, 0x0ea5e9, 0xbe123c]) {
    const tokens = new Map([...tokensOf("dark"), ...Object.entries(accentTokens(accent, [29, 33, 42])).map(([name, value]) => [name.replace("--rcord-", ""), value] as const)]);
    const read = shades(tokens);
    const shown = numberOf(inkFrom(read)("#3498db", "mention"));
    for (const ground of groundsOf("mention", read)) {
      assert.ok(contrastOf(shown, (ground[0] << 16) | (ground[1] << 8) | ground[2]) >= READABLE_CONTRAST, `${cssOf(accent)}: ${cssOf(shown)}`);
    }
  }
});

test("when no shade can be read everywhere, the one that reads best is kept", () => {
  const grounds = [[0, 0, 0], [255, 255, 255], [128, 128, 128]] as const;
  const shown = readableInk([200, 40, 40], grounds);
  assert.ok(lowestContrast(shown, grounds) >= lowestContrast([200, 40, 40], grounds));
});

test("no colour, an unknown colour and every way a theme writes one are read", () => {
  const ink = inkFrom(() => null);
  assert.equal(ink(null, "message"), null);
  assert.equal(ink("var(--x)", "message"), "var(--x)");
  assert.deepEqual(shadeOf("#1d212a"), [29, 33, 42, 1]);
  assert.deepEqual(shadeOf("#abc"), [170, 187, 204, 1]);
  assert.deepEqual(shadeOf(" rgba(99, 102, 241, 0.3) "), [99, 102, 241, 0.3]);
  assert.deepEqual(shadeOf("rgb(10% 20% 30% / 50%)"), [26, 51, 77, 0.5]);
  assert.equal(shadeOf("hsl(10 20% 30%)"), null);
  assert.equal(shadeOf("red"), null);
});

test("no component writes the colour of a role as text without making it readable", () => {
  const raw = /style:color=\{(?![^}]*\$nameInk\()[^}]*(?:memberColor|roleColor|authorColor|node\.color|group\.color|suggestion\.color|role\.color)/;
  const found = sourceFiles(".svelte").filter(({ source }) => raw.test(source)).map(({ file }) => file);
  assert.deepEqual(found, []);
  const readers = sourceFiles(".svelte").filter(({ source }) => source.includes("$nameInk(")).map(({ file }) => file).sort();
  assert.deepEqual(readers, [
    "components/ChannelPermissions.svelte",
    "components/EmbedMarkdown.svelte",
    "components/MemberList.svelte",
    "components/PopoutRoles.svelte",
    "components/RichMessage.svelte",
    "components/RoleManager.svelte",
    "components/SuggestionList.svelte",
    "components/guild/GuildMembers.svelte",
  ]);
});
