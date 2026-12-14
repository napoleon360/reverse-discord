import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import {
  AA_BODY,
  DARK_TEXT,
  LIGHT_TEXT,
  gradientSamples,
  mix,
  plateVeil,
  ratio,
  rgbOf,
  themedPalette,
  worstRatio,
} from "../src/lib/contrast.ts";
import type { Rgb } from "../src/lib/contrast.ts";
import {
  DECORATION_ITEMS,
  EFFECT_ITEMS,
  NAMEPLATE_ITEMS,
  THEME_PRESETS,
  THEME_SURFACES,
  rgbList,
} from "../src/lib/cosmetics.ts";
import {
  PLATE_VEILS,
  chatDecoration,
  decorationUrl,
  effectUrl,
  memberCosmetics,
  nameplateUrl,
  profileStill,
  readCosmetics,
  shownCosmetics,
} from "../src/lib/cosmeticIds.ts";
import { cosmeticsOf, draftOf } from "../src/lib/cosmeticDraft.ts";
import {
  OUTPUT,
  animationKind,
  clampView,
  cropFields,
  cropRect,
  drawPlan,
  initialView,
  panBy,
  rotateView,
  zoomBy,
} from "../src/lib/crop.ts";
import { canToggleRole, editsAnyRole } from "../src/lib/roleGate.ts";
import { mutualSummary, placePopout, quickDmAllowed, quickDmReady, sheetMode, stackOf } from "../src/lib/popout.ts";
import { clippedBio } from "../src/lib/profileView.ts";

const UI = join(import.meta.dirname, "..");
const SRC = join(UI, "src");
const REPO = join(UI, "..", "..", "..");

function source(relative: string): string {
  return readFileSync(join(SRC, relative), "utf8");
}

function rustCatalogue(name: string): string[] {
  const rust = readFileSync(join(REPO, "crates", "rcord-proto", "src", "full_profile.rs"), "utf8");
  const match = new RegExp(`pub const ${name}: \\[&str; \\d+\\] = \\[([^\\]]+)\\]`).exec(rust);
  assert.ok(match !== null, name);
  return [...(match[1] ?? "").matchAll(/"([a-z_]+)"/g)].map((entry) => entry[1] ?? "");
}

function composite(over: string, under: Rgb): Rgb {
  const parsed = /rgba\((\d+), (\d+), (\d+), ([\d.]+)\)/.exec(over);
  assert.ok(parsed !== null, over);
  const veil: Rgb = [Number(parsed[1]), Number(parsed[2]), Number(parsed[3])];
  return mix(under, veil, Number(parsed[4]));
}

test("the client catalogues match the server catalogues id for id", () => {
  assert.deepEqual(
    DECORATION_ITEMS.map((item) => item.id).sort(),
    rustCatalogue("AVATAR_DECORATIONS").sort(),
  );
  assert.deepEqual(
    EFFECT_ITEMS.map((item) => item.id).sort(),
    rustCatalogue("PROFILE_EFFECTS").sort(),
  );
  assert.deepEqual(
    NAMEPLATE_ITEMS.map((item) => item.id).sort(),
    rustCatalogue("NAMEPLATES").sort(),
  );
  assert.equal(DECORATION_ITEMS.length, 26);
  assert.equal(EFFECT_ITEMS.length, 12);
  assert.equal(NAMEPLATE_ITEMS.length, 12);
  for (const item of [...DECORATION_ITEMS, ...EFFECT_ITEMS, ...NAMEPLATE_ITEMS]) {
    assert.ok(item.label.length > 0 && !/undefined|NaN/.test(item.label), item.id);
  }
});

test("every cosmetic asset exists, stays local and only uses presentation attributes", () => {
  const root = join(UI, "public", "assets", "cosmetics");
  const expected = [
    ...DECORATION_ITEMS.flatMap((item) => [`decorations/${item.id}.svg`, `decorations/${item.id}.still.svg`]),
    ...EFFECT_ITEMS.flatMap((item) => [`effects/${item.id}.svg`, `effects/${item.id}.still.svg`]),
    ...NAMEPLATE_ITEMS.map((item) => `nameplates/${item.id}.svg`),
  ];
  const present = ["decorations", "effects", "nameplates"].flatMap((folder) =>
    readdirSync(join(root, folder)).map((name) => `${folder}/${name}`),
  );
  assert.deepEqual(present.sort(), expected.sort());
  for (const file of expected) {
    const svg = readFileSync(join(root, file), "utf8");
    assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"/, file);
    assert.doesNotMatch(svg, /<style|<script|<foreignObject|href=|url\((?!#)|on[a-z]+=/i, file);
    if (file.includes(".still.")) {
      assert.doesNotMatch(svg, /<animate/, file);
    }
  }
  for (const item of DECORATION_ITEMS) {
    assert.match(readFileSync(join(root, "decorations", `${item.id}.svg`), "utf8"), /<animate/, item.id);
  }
});

test("asset helpers only build same-origin paths from catalogue-shaped ids", () => {
  assert.equal(decorationUrl("nebula", false), "/assets/cosmetics/decorations/nebula.svg");
  assert.equal(decorationUrl("nebula", true), "/assets/cosmetics/decorations/nebula.still.svg");
  assert.equal(effectUrl("golden_mist", true), "/assets/cosmetics/effects/golden_mist.still.svg");
  assert.equal(nameplateUrl("cosmos"), "/assets/cosmetics/nameplates/cosmos.svg");
  for (const hostile of ["../x", "https://evil.test/a", "a/b", "", "X", "a b", "nebula.svg"]) {
    assert.equal(decorationUrl(hostile, false), null, hostile);
    assert.equal(nameplateUrl(hostile), null, hostile);
  }
  assert.deepEqual(
    readCosmetics({
      theme: { primary: 0x1e2a44, accent: 0xf2c14e },
      avatar_decoration: "nebula",
      profile_effect: "https://evil.test/x.svg",
      nameplate: "cosmos",
    }),
    { theme: { primary: 0x1e2a44, accent: 0xf2c14e }, avatar_decoration: "nebula", nameplate: "cosmos" },
  );
  assert.deepEqual(readCosmetics({ theme: { primary: 0x1000000, accent: 0 } }), {});
  assert.equal(readCosmetics(null), undefined);
  assert.equal(readCosmetics([1]), undefined);
});

test("the contrast engine keeps body, muted and pill text at 4.5:1 on extreme pairs", () => {
  assert.equal(Math.round(ratio(LIGHT_TEXT, [0, 0, 0]) * 100) / 100, 21);
  assert.equal(Math.round(ratio([119, 119, 119], [255, 255, 255]) * 100) / 100, 4.48);
  const pairs: Array<[number, number]> = [
    [0x000000, 0xffffff],
    [0xffffff, 0x000000],
    [0x777777, 0x777777],
    [0x767676, 0x787878],
    [0xff0000, 0x00ff00],
    [0xffff00, 0x0000ff],
    [0x00ffff, 0xff00ff],
    [0xffffff, 0xffffff],
    [0x000000, 0x000000],
    ...THEME_PRESETS.map((preset): [number, number] => [preset.primary, preset.accent]),
  ];
  for (const [primary, accent] of pairs) {
    const palette = themedPalette(primary, accent);
    const text = rgbOf(Number.parseInt(palette.text.slice(1), 16));
    const muted = rgbOf(Number.parseInt(palette.muted.slice(1), 16));
    const panels = gradientSamples(primary, accent, 33).map((sample) => composite(palette.panel, sample));
    const pills = panels.map((panel) => composite(palette.pill, panel));
    const label = `${primary.toString(16)}→${accent.toString(16)}`;
    assert.ok(worstRatio(text, panels) >= AA_BODY, `${label} body`);
    assert.ok(worstRatio(muted, panels) >= AA_BODY, `${label} muted`);
    assert.ok(worstRatio(text, pills) >= AA_BODY, `${label} pill`);
    assert.ok(palette.ratio >= AA_BODY, label);
  }
  const middle = rgbOf(0x777777);
  assert.ok(ratio(DARK_TEXT, middle) < AA_BODY && ratio(LIGHT_TEXT, middle) < AA_BODY);
});

test("nameplates keep every theme's member names readable behind their veil", () => {
  assert.deepEqual(Object.keys(PLATE_VEILS).sort(), Object.keys(THEME_SURFACES).sort());
  for (const [theme, surface] of Object.entries(THEME_SURFACES)) {
    const bases = rgbList([surface.sidebar, surface.hover]);
    const veils = PLATE_VEILS[theme] ?? {};
    assert.deepEqual(Object.keys(veils).sort(), NAMEPLATE_ITEMS.map((plate) => plate.id).sort(), theme);
    for (const plate of NAMEPLATE_ITEMS) {
      const veil = veils[plate.id] ?? 1;
      assert.ok(veil <= 0.8, `${theme} ${plate.id} hides the text pill art at ${veil}`);
      for (const text of rgbList([surface.text, surface.strong])) {
        for (const base of bases) {
          const needed = plateVeil(text, base, rgbList(plate.colors), 0);
          assert.ok(needed <= veil, `${theme} ${plate.id} needs ${needed}`);
          const worst = worstRatio(text, rgbList(plate.colors).map((stop) => mix(stop, base, veil)));
          assert.ok(worst >= Math.min(AA_BODY, ratio(text, base)) - 1e-9, `${theme} ${plate.id}`);
        }
      }
    }
  }
});

function themeTokens(css: string, selector: string): Record<string, string> {
  const start = css.indexOf(selector);
  assert.ok(start >= 0, selector);
  const block = css.slice(start, css.indexOf("}", start));
  const tokens: Record<string, string> = {};
  for (const match of block.matchAll(/--rcord-([a-z-]+):\s*(#[0-9a-f]{6});/g)) {
    tokens[match[1] ?? ""] = match[2] ?? "";
  }
  return tokens;
}

test("the contrast surfaces are the live theme colours, not a stale copy", () => {
  const css = source("theme.css");
  const dark = themeTokens(css, ':where(:root, :root[data-theme="dark"])');
  for (const [theme, surface] of Object.entries(THEME_SURFACES)) {
    const own = theme === "dark" ? dark : { ...dark, ...themeTokens(css, `:where(:root[data-theme="${theme}"])`) };
    assert.deepEqual(
      surface,
      {
        sidebar: own["surface-sidebar"],
        hover: own["surface-raised"],
        text: own["text-normal"],
        strong: own["text-strong"],
        muted: own["text-muted"],
        faint: own["text-faint"],
      },
      theme,
    );
  }
});

test("crop math turns first, keeps the frame covered and writes fixed decimals", () => {
  const image = { width: 600, height: 200 };
  const frame = { width: 240, height: 240 };
  const start = initialView();
  assert.deepEqual(cropRect(start, image, frame), { x: 1 / 3, y: 0, w: 1 / 3, h: 1 });
  const dragged = panBy(start, 10_000, 0, image, frame);
  assert.equal(cropRect(dragged, image, frame).x, 0);
  const zoomed = zoomBy(start, 5, image, frame);
  assert.equal(zoomed.zoom, 3);
  assert.equal(zoomBy(start, -5, image, frame).zoom, 1);
  const turned = rotateView(start, image, frame);
  assert.equal(turned.rotation, 90);
  assert.deepEqual(cropRect(turned, image, frame), { x: 0, y: 1 / 3, w: 1, h: 1 / 3 });
  assert.equal(rotateView(rotateView(rotateView(turned, image, frame), image, frame), image, frame).rotation, 0);
  const fields = cropFields({ x: 1e-7, y: 0.9999999, w: 0.5, h: 0.4 }, 270);
  for (const key of ["crop_x", "crop_y", "crop_w", "crop_h"] as const) {
    assert.match(fields[key] ?? "", /^\d\.\d{6}$/, key);
  }
  assert.equal(fields.rotation, "270");
  assert.ok(Number(fields.crop_y) + Number(fields.crop_h) <= 1);
  const tight = cropFields({ x: 0.3333337, y: 0.6666667, w: 0.6666667, h: 0.3333337 }, 0);
  assert.ok(Number(tight.crop_x) + Number(tight.crop_w) <= 1);
  assert.ok(Number(tight.crop_y) + Number(tight.crop_h) <= 1);
  const clamped = clampView({ zoom: Number.NaN, x: 999, y: -999, rotation: 0 }, image, frame);
  assert.equal(clamped.zoom, 1);
  const plan = drawPlan({ x: 0.25, y: 0, w: 0.5, h: 1 }, { width: 400, height: 200 }, 0, "avatar");
  assert.deepEqual(plan.canvas, OUTPUT.avatar);
  assert.equal(plan.scale, 512 / 200);
  assert.equal(plan.shiftX, -256);
  assert.deepEqual(OUTPUT.banner, { width: 960, height: 384 });
});

test("animation is detected from magic bytes, not from the declared type", () => {
  const bytes = (text: string, extra: number[] = []) => new Uint8Array([...Array.from(text, (c) => c.charCodeAt(0)), ...extra]);
  assert.equal(animationKind(bytes("GIF89a")), "gif");
  assert.equal(animationKind(bytes("GIF87a")), "gif");
  const header = (flags: number) => {
    const raw = bytes("RIFF\0\0\0\0WEBPVP8X", [10, 0, 0, 0, flags]);
    return raw;
  };
  assert.equal(animationKind(header(0x02)), "webp");
  assert.equal(animationKind(header(0x10)), null);
  assert.equal(animationKind(bytes("\x89PNG\r\n\x1a\n")), null);
  assert.equal(animationKind(new Uint8Array([0xff, 0xd8, 0xff])), null);
});

test("the + and × role controls follow the server hierarchy", () => {
  const manager = { owner: false, manages: true, admin: false, permissions: 0b0111, top: 5 };
  const owner = { owner: true, manages: true, admin: true, permissions: 0, top: Number.POSITIVE_INFINITY };
  const member = { owner: false, manages: false, admin: false, permissions: 0b0111, top: 9 };
  const admin = { ...manager, admin: true, permissions: 0 };
  const below = { self: false, owner: false, top: 2 };
  const level = { self: false, owner: false, top: 5 };
  const above = { self: false, owner: false, top: 7 };
  const guildOwner = { self: false, owner: true, top: Number.NEGATIVE_INFINITY };
  const self = { self: true, owner: false, top: 5 };
  const role = (position: number, permissions = 0, managed = false) => ({ position, everyone: false, managed, permissions });
  assert.equal(canToggleRole(manager, below, role(2), true), true);
  assert.equal(canToggleRole(manager, below, role(7), true), false);
  assert.equal(canToggleRole(manager, below, role(5), true), false);
  assert.equal(canToggleRole(manager, level, role(2), true), false);
  assert.equal(canToggleRole(manager, above, role(2), true), false);
  assert.equal(canToggleRole(manager, guildOwner, role(2), true), false);
  assert.equal(canToggleRole(manager, self, role(2), true), true);
  assert.equal(canToggleRole(member, below, role(2), true), false);
  assert.equal(canToggleRole(manager, below, role(2, 0b1000), true), false);
  assert.equal(canToggleRole(manager, below, role(2, 0b1000), false), true);
  assert.equal(canToggleRole(admin, below, role(2, 0b1000), true), true);
  assert.equal(canToggleRole(manager, below, role(2, 0, true), false), false);
  assert.equal(canToggleRole(owner, above, role(2, 0, true), true), false);
  assert.equal(canToggleRole(owner, above, role(7, 0b1111), true), true);
  assert.equal(canToggleRole(owner, below, { position: 0, everyone: true, managed: false, permissions: 0 }, true), false);
  assert.equal(editsAnyRole(manager, below), true);
  assert.equal(editsAnyRole(manager, above), false);
  assert.equal(editsAnyRole(member, below), false);
});

test("the popout sits beside its anchor and never leaves the viewport", () => {
  const viewport = { width: 1280, height: 720 };
  const card = { width: 340, height: 560 };
  assert.deepEqual(placePopout({ left: 40, top: 100, right: 80, bottom: 140 }, { x: 0, y: 0 }, card, viewport), {
    left: 92,
    top: 100,
    side: "right",
  });
  const fromList = placePopout({ left: 1040, top: 650, right: 1270, bottom: 690 }, { x: 0, y: 0 }, card, viewport);
  assert.equal(fromList.side, "left");
  assert.equal(fromList.left, 1040 - 12 - 340);
  assert.equal(fromList.top, 720 - 560 - 8);
  const keyboard = placePopout(null, { x: 5000, y: -40 }, card, viewport);
  assert.ok(keyboard.left + card.width <= viewport.width - 8 && keyboard.top >= 8);
  const narrow = placePopout({ left: 10, top: 10, right: 380, bottom: 40 }, { x: 0, y: 0 }, card, { width: 390, height: 844 });
  assert.ok(narrow.left >= 8 && narrow.left + card.width <= 390);
  assert.equal(sheetMode(390), true);
  assert.equal(sheetMode(1280), false);
});

test("mutual stacks, bios and the quick message stay tidy", () => {
  assert.deepEqual(stackOf([1, 2, 3, 4, 5]), { shown: [1, 2, 3], extra: 2 });
  assert.deepEqual(stackOf([1]), { shown: [1], extra: 0 });
  assert.deepEqual(mutualSummary(1, 3), ["1 ami en commun", "3 serveurs en commun"]);
  assert.deepEqual(mutualSummary(0, 0), []);
  assert.equal(clippedBio("court").clipped, false);
  const long = clippedBio("é".repeat(300));
  assert.equal(long.clipped, true);
  assert.equal(Array.from(long.text).length, 190);
  assert.equal(quickDmReady("  ", false), false);
  assert.equal(quickDmReady("Salut", true), false);
  assert.equal(quickDmReady("Salut", false), true);
  assert.equal(quickDmReady("x".repeat(2001), false), false);
  const peer = { self: false, system: false, bot: false, official: false, blocked: false };
  assert.equal(quickDmAllowed(peer), true);
  assert.equal(quickDmAllowed({ ...peer, self: true }), false);
  assert.equal(quickDmAllowed({ ...peer, system: true }), false);
  assert.equal(quickDmAllowed({ ...peer, blocked: true }), false);
  assert.equal(quickDmAllowed({ ...peer, bot: true }), false);
  assert.equal(quickDmAllowed({ ...peer, bot: true, official: true }), true);
});

test("reduced motion freezes profile art unless the person overrides it", () => {
  const auto = { mode: "auto" as const, chatDecorations: false, hideOthers: false };
  assert.equal(profileStill(auto, true), true);
  assert.equal(profileStill(auto, false), false);
  assert.equal(profileStill({ ...auto, mode: "full" }, true), false);
  assert.equal(profileStill({ ...auto, mode: "reduce" }, false), true);
  const cosmetics = { avatar_decoration: "nebula" };
  assert.equal(shownCosmetics(cosmetics, { ...auto, hideOthers: true }, false), undefined);
  assert.deepEqual(shownCosmetics(cosmetics, { ...auto, hideOthers: true }, true), cosmetics);
  assert.deepEqual(shownCosmetics(cosmetics, auto, false), cosmetics);
});

test("drafts round-trip, server overrides win field by field and chat decorations stay opt-in", () => {
  const full = {
    theme: { primary: 0x1e2a44, accent: 0xf2c14e },
    avatar_decoration: "nebula",
    profile_effect: "starfall",
    nameplate: "cosmos",
  };
  assert.deepEqual(draftOf(undefined), { theme: null, avatar_decoration: null, profile_effect: null, nameplate: null });
  assert.deepEqual(cosmeticsOf(draftOf(full)), full);
  assert.deepEqual(cosmeticsOf(draftOf({ nameplate: "cosmos" })), { nameplate: "cosmos" });
  const merged = memberCosmetics(full, { nameplate: "dusk" });
  assert.equal(merged?.nameplate, "dusk");
  assert.deepEqual(merged?.theme, full.theme);
  assert.equal(memberCosmetics(full, null), full);
  const off = { mode: "auto" as const, chatDecorations: false, hideOthers: false };
  const on = { ...off, chatDecorations: true };
  assert.equal(chatDecoration(full, off, true, false), null);
  const live = chatDecoration(full, on, false, false);
  assert.match(live?.still ?? "", /^\/assets\/cosmetics\/decorations\/nebula\.still\.svg$/);
  assert.match(live?.moving ?? "", /^\/assets\/cosmetics\/decorations\/nebula\.svg$/);
  assert.equal(chatDecoration(full, on, false, true)?.moving, live?.still);
  assert.equal(chatDecoration(full, { ...on, hideOthers: true }, false, false), null);
  assert.notEqual(chatDecoration(full, { ...on, hideOthers: true }, true, false), null);
  assert.equal(chatDecoration({ avatar_decoration: "../x" }, on, false, false), null);
  assert.equal(chatDecoration({}, on, false, false), null);
});

test("the editors send every cosmetic and every upload goes through the lazy cropper", () => {
  const details = source("components/settings/ProfileDetailsSettings.svelte");
  for (const field of ["theme:", "avatar_decoration:", "profile_effect:", "nameplate:"]) {
    assert.ok(details.includes(field), field);
  }
  const guild = source("components/GuildProfileSettings.svelte");
  for (const field of ["avatar_decoration: draft.avatar_decoration", "profile_effect: draft.profile_effect", "nameplate: draft.nameplate"]) {
    assert.ok(guild.includes(field), field);
  }
  for (const host of ["components/settings/ProfilesSettings.svelte", "components/GuildProfileSettings.svelte"]) {
    assert.match(source(host), /import\("\.\.?\/(\.\.\/)?AvatarCropModal\.svelte"\)/, host);
    assert.doesNotMatch(source(host), /^\s*import AvatarCropModal/m, host);
  }
  const accessibility = source("components/settings/AccessibilitySettings.svelte");
  for (const id of ["a11y-profile-reduced", "a11y-chat-decorations", "a11y-hide-others"]) {
    assert.ok(accessibility.includes(id), id);
  }
});

test("startup code only carries the cosmetic id helpers", () => {
  for (const eager of ["lib/store.ts", "lib/cosmeticIds.ts", "lib/profileMotion.ts"]) {
    assert.doesNotMatch(source(eager), /from "\.\/(cosmetics|contrast|crop|memberPopout)"/, eager);
  }
  for (const eager of ["App.svelte", "components/MemberList.svelte", "components/GuildMessage.svelte"]) {
    assert.doesNotMatch(source(eager), /from "\.\.?\/(lib\/)?(cosmetics|contrast|crop|memberPopout)"|import AvatarCropModal/, eager);
  }
  assert.match(source("components/GlobalLayers.svelte"), /import\("\.\/MemberPopout\.svelte"\)/);
});
