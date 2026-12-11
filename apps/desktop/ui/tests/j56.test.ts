import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { AA_BODY, themedPalette } from "../src/lib/contrast.ts";
import {
  APP_ICON_ITEMS,
  DECORATION_ITEMS,
  EFFECT_ITEMS,
  FRAME_ITEMS,
  NAMEPLATE_ITEMS,
  NAME_FONT_ITEMS,
  TAG_BADGE_ITEMS,
  TYPING_ITEMS,
} from "../src/lib/cosmetics.ts";
import {
  contrastOf,
  decorationOf,
  memberCosmetics,
  nameLook,
  readCosmetics,
  readWornTag,
  readableNameColor,
  tagBadgeUrl,
} from "../src/lib/cosmeticIds.ts";
import {
  LOCKED_BADGE_KEYS,
  PERSONAL_BADGE_KEYS,
  arrangedKeys,
  colorFromHex,
  entranceKey,
  entranceOfKey,
  identityDraftOf,
  identityPatch,
  movedKey,
  readEntrance,
  readLayout,
  styled,
  toggledHidden,
} from "../src/lib/identityDraft.ts";
import { entranceAllowed, entranceCue, entranceGain } from "../src/lib/entranceGate.ts";
import { CHANNEL_PERMISSION_FLAGS, PERMISSION_FLAGS } from "../src/lib/permissionFlags.ts";
import * as permissions from "../src/lib/permissions.ts";

const UI = join(import.meta.dirname, "..");
const SRC = join(UI, "src");
const REPO = join(UI, "..", "..", "..");
const THEMES = ["dark", "light", "midnight_obsidian", "abyssal_cyan", "crimson_eclipse", "emerald_forest"] as const;
const NAME_TOKENS = [
  "bg-primary",
  "bg-secondary",
  "bg-secondary-alt",
  "bg-tertiary",
  "bg-floating",
  "bg-hover",
  "bg-message-hover",
  "bg-selected",
  "bg-selected-strong",
  "surface-raised",
  "surface-sidebar",
];

function source(relative: string): string {
  return readFileSync(join(SRC, relative), "utf8");
}

function protoList(name: string): string[] {
  const rust = readFileSync(join(REPO, "crates", "rcord-proto", "src", "identity.rs"), "utf8");
  const match = new RegExp(`pub const ${name}: \\[&str; \\d+\\] = \\[([^\\]]+)\\]`).exec(rust);
  assert.ok(match !== null, name);
  return [...(match[1] ?? "").matchAll(/"([a-z_]+)"/g)].map((entry) => entry[1] ?? "");
}

function protoEnum(name: string): string[] {
  const rust = readFileSync(join(REPO, "crates", "rcord-proto", "src", "identity.rs"), "utf8");
  const match = new RegExp(`pub enum ${name} \\{([^}]+)\\}`).exec(rust);
  assert.ok(match !== null, name);
  return [...(match[1] ?? "").matchAll(/([A-Z][a-z]+),/g)].map((entry) => (entry[1] ?? "").toLowerCase());
}

function themeTokens(css: string, theme: string): Record<string, number> {
  const read = (selector: string): Record<string, number> => {
    const start = css.indexOf(selector);
    assert.ok(start >= 0, selector);
    const block = css.slice(start, css.indexOf("}", start));
    const tokens: Record<string, number> = {};
    for (const match of block.matchAll(/--rcord-([a-z-]+):\s*#([0-9a-f]{6});/g)) {
      tokens[match[1] ?? ""] = Number.parseInt(match[2] ?? "0", 16);
    }
    return tokens;
  };
  const dark = read(':where(:root, :root[data-theme="dark"])');
  return theme === "dark" ? dark : { ...dark, ...read(`:where(:root[data-theme="${theme}"])`) };
}

test("the J56 catalogues match the server id for id and keep every older cosmetic", () => {
  assert.deepEqual(TAG_BADGE_ITEMS.map((item) => item.id), protoList("TAG_BADGES"));
  assert.deepEqual(FRAME_ITEMS.map((item) => item.id), protoList("PROFILE_FRAMES"));
  assert.deepEqual(LOCKED_BADGE_KEYS, protoList("LOCKED_BADGES"));
  assert.deepEqual([...PERSONAL_BADGE_KEYS].sort(), protoList("PERSONAL_BADGES").sort());
  assert.deepEqual(NAME_FONT_ITEMS.map((item) => item.id), protoEnum("NameFont"));
  assert.deepEqual(APP_ICON_ITEMS.map((item) => item.id), protoEnum("AppIcon"));
  assert.deepEqual(TYPING_ITEMS.map((item) => item.id), protoEnum("TypingIndicator"));
  assert.equal(TAG_BADGE_ITEMS.length, 20);
  assert.equal(FRAME_ITEMS.length, 6);
  assert.equal(DECORATION_ITEMS.length, 26);
  assert.equal(EFFECT_ITEMS.length, 12);
  assert.equal(NAMEPLATE_ITEMS.length, 12);
  const before = {
    decorations: "aurora ember frost neon sakura gold stellar ocean wings ivy nebula crest dragon seraph amethyst blaze storm bloom kitsune arcade",
    effects: "borealis starfall embers crystals spectral golden_mist petals bubbles fireflies",
    nameplates: "dusk lagoon forest ember aurora sakura cosmos slate circuit koi peaks meadow",
  };
  for (const [items, ids] of [
    [DECORATION_ITEMS, before.decorations],
    [EFFECT_ITEMS, before.effects],
    [NAMEPLATE_ITEMS, before.nameplates],
  ] as const) {
    const kept = items.map((item) => item.id);
    for (const id of ids.split(" ")) {
      assert.ok(kept.includes(id), id);
    }
  }
  for (const item of [...TAG_BADGE_ITEMS, ...FRAME_ITEMS, ...NAME_FONT_ITEMS, ...APP_ICON_ITEMS, ...TYPING_ITEMS]) {
    assert.ok(item.label.length > 0, item.id);
  }
});

test("tag badges and app icons are local, script-free SVG files", () => {
  const tags = join(UI, "public", "assets", "cosmetics", "tags");
  assert.deepEqual(
    readdirSync(tags).sort(),
    TAG_BADGE_ITEMS.map((item) => `${item.id}.svg`).sort(),
  );
  for (const item of TAG_BADGE_ITEMS) {
    const svg = readFileSync(join(tags, `${item.id}.svg`), "utf8");
    assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"/, item.id);
    assert.doesNotMatch(svg, /<style|<script|<foreignObject|href=|url\(|on[a-z]+=/i, item.id);
    assert.equal(tagBadgeUrl(item.id), `/assets/cosmetics/tags/${item.id}.svg`);
  }
  for (const hostile of ["../x", "https://evil.test/a", "", "Shield", "a b"]) {
    assert.equal(tagBadgeUrl(hostile), null, hostile);
  }
  for (const item of APP_ICON_ITEMS) {
    assert.ok(existsSync(join(REPO, "apps", "desktop", "src-tauri", "icons", "app", `${item.id}.png`)), item.id);
    if (item.id !== "classic") {
      const svg = readFileSync(join(UI, "public", "icons", "app", `${item.id}.svg`), "utf8");
      assert.doesNotMatch(svg, /<script|<foreignObject|href=|on[a-z]+=/i, item.id);
    }
  }
});

test("worn tags and instance decorations are only read from server-shaped values", () => {
  const tag = { guild_id: "123", text: "RCD", badge: "shield", color: 0x6366f1 };
  assert.deepEqual(readWornTag(tag), tag);
  for (const hostile of [
    { ...tag, text: "TOOLONG" },
    { ...tag, text: "é1" },
    { ...tag, text: "A" },
    { ...tag, badge: "../x" },
    { ...tag, color: 0x1000000 },
    { ...tag, guild_id: "abc" },
  ]) {
    assert.equal(readWornTag(hostile), undefined, JSON.stringify(hostile));
  }
  const custom = { id: "77", url: "/api/v1/decorations/77/image", still_url: "/api/v1/decorations/77/still", animated: true };
  assert.deepEqual(readCosmetics({ custom_decoration: custom })?.custom_decoration, custom);
  assert.equal(readCosmetics({ custom_decoration: { ...custom, url: "https://evil.test/a.gif" } })?.custom_decoration, undefined);
  assert.equal(readCosmetics({ custom_decoration: { ...custom, still_url: "/api/v1/decorations/78/still" } })?.custom_decoration, undefined);
  assert.equal(decorationOf({ custom_decoration: custom }, false), custom.url);
  assert.equal(decorationOf({ custom_decoration: custom }, true), custom.still_url);
  assert.equal(decorationOf({ custom_decoration: { ...custom, animated: false } }, false), custom.still_url);
  assert.equal(decorationOf({ avatar_decoration: "nebula" }, true), "/assets/cosmetics/decorations/nebula.still.svg");
  const merged = memberCosmetics({ custom_decoration: custom }, { avatar_decoration: "nebula" });
  assert.equal(merged?.custom_decoration, undefined);
  assert.equal(merged?.avatar_decoration, "nebula");
  assert.deepEqual(readCosmetics({ display_name_style: { font: "serif", color: 0xff0000, gradient: 0x00ff00 } })?.display_name_style, {
    font: "serif",
    color: 0xff0000,
    gradient: 0x00ff00,
  });
  assert.deepEqual(readCosmetics({ display_name_style: { font: "serif", gradient: 0x00ff00 } })?.display_name_style, { font: "serif" });
  assert.equal(readCosmetics({ display_name_style: { font: "comic" } })?.display_name_style, undefined);
  assert.equal(readCosmetics({ profile_frame: "../gilded" })?.profile_frame, undefined);
});

test("name colours reach 4.5:1 on every surface of the six themes, even yellow or white", () => {
  const css = source("theme.css");
  const extremes = [0xffffff, 0xffff00, 0x000000, 0x0000ff, 0x777777, 0xff00ff, 0x00ffff, 0x111111, 0xfafafa];
  for (const theme of THEMES) {
    const tokens = themeTokens(css, theme);
    for (const color of extremes) {
      const shown = readableNameColor(color, theme);
      for (const token of NAME_TOKENS) {
        const surface = tokens[token];
        assert.ok(surface !== undefined, `${theme} ${token}`);
        assert.ok(contrastOf(shown, surface) >= 4.5, `${theme} ${color.toString(16)} on ${token}`);
      }
    }
    for (const [from, to] of [
      [0xff0000, 0x0000ff],
      [0xffff00, 0xffffff],
      [0x00ff00, 0xff00ff],
      [0x000000, 0xffffff],
    ] as const) {
      const look = nameLook({ display_name_style: { font: "mono", color: from, gradient: to } }, theme, false);
      assert.equal(look?.font, "mono");
      const start = Number.parseInt((look?.color ?? "#").slice(1), 16);
      const end = Number.parseInt((look?.gradient ?? "#").slice(1), 16);
      for (let step = 0; step <= 16; step += 1) {
        const share = step / 16;
        const channel = (shift: number): number =>
          Math.round(((start >> shift) & 255) * (1 - share) + ((end >> shift) & 255) * share) << shift;
        const middle = channel(16) | channel(8) | channel(0);
        for (const token of NAME_TOKENS) {
          assert.ok(contrastOf(middle, tokens[token] ?? 0) >= 4.5, `${theme} ${from.toString(16)}→${to.toString(16)} at ${share} on ${token}`);
        }
      }
    }
    const role = nameLook({ display_name_style: { font: "rounded", color: 0xffff00 } }, theme, true);
    assert.deepEqual(role, { font: "rounded", color: null, gradient: null });
  }
  assert.equal(readableNameColor(0x6366f1, "dark", 3) === readableNameColor(0x6366f1, "dark"), false);
});

test("two-colour themes stay readable from #FFFFFF to #FFFF00", () => {
  for (const [primary, accent] of [
    [0xffffff, 0xffff00],
    [0xffff00, 0xffffff],
    [0xffffff, 0xfffffe],
    [0x000000, 0xffff00],
  ] as const) {
    const palette = themedPalette(primary, accent);
    assert.ok(palette.ratio >= AA_BODY, `${primary.toString(16)}→${accent.toString(16)}`);
  }
  const global = { theme: { primary: 0x101010, accent: 0x202020 } };
  const server = { theme: { primary: 0xffffff, accent: 0xffff00 } };
  assert.deepEqual(memberCosmetics(global, server)?.theme, server.theme);
  assert.deepEqual(memberCosmetics(global, null)?.theme, global.theme);
  assert.equal(memberCosmetics(undefined, null)?.theme, undefined);
});

test("the identity patch is tri-state: absent keeps, null removes, a value sets", () => {
  const base = identityDraftOf(
    readCosmetics({
      profile_frame: "gilded",
      display_name_style: { font: "mono", color: 0x112233 },
      tag: { guild_id: "9", text: "GG", badge: "star", color: 0xff0000 },
    }),
  );
  assert.deepEqual(base, { frame: "gilded", nameStyle: { font: "mono", color: 0x112233 }, tagGuildId: "9", customDecoration: null });
  assert.deepEqual(identityPatch(base, base), {});
  assert.deepEqual(identityPatch(base, { ...base, frame: null, tagGuildId: null }), { profile_frame: null, active_tag_guild_id: null });
  assert.deepEqual(identityPatch(base, { ...base, nameStyle: null }), { display_name_style: null });
  assert.deepEqual(identityPatch(base, { ...base, nameStyle: styled(base.nameStyle, { gradient: 0xabcdef }) }), {
    display_name_style: { font: "mono", color: "#112233", gradient: "#abcdef" },
  });
  assert.deepEqual(identityPatch(base, { ...base, customDecoration: "55" }), { custom_decoration_id: "55" });
  assert.equal(styled(null, { font: "default" }), null);
  assert.deepEqual(styled({ font: "serif", color: 1, gradient: 2 }, { color: null }), { font: "serif" });
  assert.equal(styled({ font: "default", color: 1 }, { color: null }), null);
  assert.equal(colorFromHex("#ABCDEF"), 0xabcdef);
  assert.equal(colorFromHex("red"), null);
  assert.equal(colorFromHex("#12345"), null);
});

test("badge order moves by keyboard steps and protected badges can never be hidden", () => {
  const owned = ["bot", "active_developer", "pioneer", "seniority", "voice_hours"];
  const layout = readLayout({ order: ["voice_hours", "bot", "evil"], hidden: ["system", "pioneer"] });
  assert.deepEqual(layout, { order: ["voice_hours"], hidden: ["pioneer"] });
  const order = arrangedKeys(owned, layout);
  assert.deepEqual(order, ["voice_hours", "active_developer", "pioneer", "seniority"]);
  assert.deepEqual(movedKey(order, "pioneer", -1), ["voice_hours", "pioneer", "active_developer", "seniority"]);
  assert.deepEqual(movedKey(order, "voice_hours", -1), order);
  assert.deepEqual(movedKey(order, "seniority", 1), order);
  assert.deepEqual(toggledHidden([], "official", true), []);
  assert.deepEqual(toggledHidden([], "guild_moderator", true), []);
  assert.deepEqual(toggledHidden(["pioneer"], "pioneer", false), []);
  assert.deepEqual(toggledHidden([], "seniority", true), ["seniority"]);
  for (const locked of LOCKED_BADGE_KEYS) {
    assert.ok(!PERSONAL_BADGE_KEYS.includes(locked), locked);
  }
});

test("entrance sounds respect the listener's switch, channel, deafen and soundboard volume", () => {
  const gate = { enabled: true, connected: true, sameChannel: true, deafened: false, ignored: false };
  assert.equal(entranceAllowed(gate), true);
  for (const key of ["enabled", "connected", "sameChannel"] as const) {
    assert.equal(entranceAllowed({ ...gate, [key]: false }), false, key);
  }
  assert.equal(entranceAllowed({ ...gate, deafened: true }), false);
  assert.equal(entranceAllowed({ ...gate, ignored: true }), false);
  assert.equal(entranceGain(undefined, 100), 0.5);
  assert.equal(entranceGain(0.4, 50), 0.2);
  assert.equal(entranceGain(9, 100), 1);
  assert.equal(entranceGain(0.5, 0), 0);
  assert.equal(entranceGain(Number.NaN, Number.NaN), 0.5);
  assert.deepEqual(entranceCue({ builtin: "tada" }), { builtin: "tada", soundId: null, guildId: null });
  assert.deepEqual(entranceCue({ sound_id: "4", guild_id: "2" }), { builtin: null, soundId: "4", guildId: "2" });
  assert.equal(entranceCue({ sound_id: "4" }), null);
  assert.equal(entranceCue({ builtin: "tada", sound_id: "4", guild_id: "2" }), null);
  assert.equal(entranceCue({}), null);
  assert.deepEqual(readEntrance({ builtin: "tada", name: "Tada" }), { builtin: "tada" });
  assert.deepEqual(readEntrance({ sound_id: "12", guild_id: "3" }), { sound_id: "12" });
  assert.equal(readEntrance({ sound_id: "../1" }), null);
  for (const key of ["none", "builtin:tada", "sound:12"]) {
    assert.equal(entranceKey(entranceOfKey(key)), key);
  }
});

test("permission flags and their bits agree with the permission constants", () => {
  const constants = permissions as unknown as Record<string, number>;
  assert.equal(PERMISSION_FLAGS.length, 24);
  assert.equal(new Set(PERMISSION_FLAGS.map((flag) => flag.bit)).size, PERMISSION_FLAGS.length);
  let all = 0;
  for (const flag of PERMISSION_FLAGS) {
    assert.equal(constants[flag.key], flag.bit, flag.key);
    all |= flag.bit;
  }
  assert.equal(all, permissions.ALL_PERMISSIONS);
  assert.equal(permissions.USE_SOUNDBOARD, 1 << 23);
  let channel = 0;
  for (const flag of CHANNEL_PERMISSION_FLAGS) {
    channel |= flag.bit;
  }
  assert.equal(channel, permissions.CHANNEL_PERMISSIONS);
  assert.ok(PERMISSION_FLAGS.some((flag) => flag.key === "USE_SOUNDBOARD" && flag.label === "Utiliser le soundboard"));
});

test("J56 identity code stays out of the startup chunk and layers never catch the pointer", () => {
  for (const eager of ["lib/store.ts", "lib/cosmeticIds.ts", "lib/identityPrefs.ts", "main.ts"]) {
    assert.doesNotMatch(
      source(eager),
      /from "\.\.?\/(lib\/)?(cosmetics|identityDraft|entrancePlayer|permissionFlags|desktopIcon)"/,
      eager,
    );
  }
  assert.match(source("lib/store.ts"), /import\("\.\/entrancePlayer"\)/);
  assert.match(source("lib/identityPrefs.ts"), /import\("\.\/desktopIcon"\)/);
  assert.match(source("components/settings/ProfilesSettings.svelte"), /import\("\.\/ProfileDetailsSettings\.svelte"\)/);
  assert.doesNotMatch(source("components/settings/ProfilesSettings.svelte"), /^\s*import ProfileDetailsSettings/m);
  assert.match(source("components/GlobalLayers.svelte"), /import\("\.\/TagCardPopover\.svelte"\)/);
  assert.match(source("App.svelte"), /layersWanted = \$derived\([\s\S]*?\$tagCard !== null/);
  assert.match(source("components/GuildSettings.svelte"), /import\("\.\/guild\/GuildIdentity\.svelte"\)/);
  assert.match(source("components/AdminPanel.svelte"), /import\("\.\/admin\/CustomDecorations\.svelte"\)/);
  for (const eager of ["components/MemberList.svelte", "components/GuildMessage.svelte", "components/TagPill.svelte"]) {
    assert.doesNotMatch(source(eager), /from "\.\.?\/(lib\/)?(cosmetics|identityDraft)"|import ProfileFrame/, eager);
  }
  const frame = source("components/ProfileFrame.svelte");
  assert.match(frame, /pointer-events:\s*none/);
  const theme = source("theme.css");
  for (const font of ["mono", "serif", "condensed", "rounded"]) {
    assert.match(theme, new RegExp(`\\.rcord-name\\[data-name-font="${font}"\\]`), font);
  }
  assert.match(source("components/TypingBar.svelte"), /data-style=\{\$typingStyle\}/);
});
