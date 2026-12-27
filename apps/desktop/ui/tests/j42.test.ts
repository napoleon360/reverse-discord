import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  CINEMA_IDLE_MS,
  IdleTimer,
  nominalHeight,
  pointerMoved,
  qualityBadge,
  readStripOpen,
  streamTitle,
  writeStripOpen,
} from "../src/lib/cinema.ts";
import type { IdleClock } from "../src/lib/cinema.ts";
import {
  APP_DISCOVER_TABS,
  BANNER_TONES,
  DISCOVER_HERO,
  DISCOVER_SECTIONS,
  DISCOVER_TABS,
  appCategoryLabel,
  bannerTone,
  cleanTags,
  discoverQuery,
  filterApps,
  filterGuilds,
  readDiscoverable,
  readDiscoverableApps,
} from "../src/lib/discover.ts";
import type { DiscoverableApp, DiscoverableGuild } from "../src/lib/discover.ts";
import { sharedModule } from "./support/render.ts";

const { ICONS } = await sharedModule<typeof import("../src/lib/icons.ts")>("lib/icons");

const source = (path: string): string =>
  readFileSync(new URL(path, import.meta.url), "utf8").replace(/\r\n/g, "\n");

class FakeClock implements IdleClock {
  now = 0;
  private next = 1;
  private readonly pending = new Map<number, { at: number; run: () => void }>();

  set = (run: () => void, delay: number): unknown => {
    const handle = this.next++;
    this.pending.set(handle, { at: this.now + delay, run });
    return handle;
  };

  clear = (handle: unknown): void => {
    this.pending.delete(handle as number);
  };

  advance(ms: number): void {
    const target = this.now + ms;
    for (;;) {
      const due = [...this.pending.entries()]
        .filter(([, timer]) => timer.at <= target)
        .sort((left, right) => left[1].at - right[1].at)[0];
      if (due === undefined) {
        break;
      }
      this.pending.delete(due[0]);
      this.now = due[1].at;
      due[1].run();
    }
    this.now = target;
  }
}

function guild(id: string, name: string, category: DiscoverableGuild["category"], description = ""): DiscoverableGuild {
  return {
    id,
    name,
    description,
    category,
    icon_url: null,
    banner_url: null,
    member_count: 1,
    online_count: 0,
    joined: false,
    verified: false,
  };
}

function application(id: string, name: string, category: DiscoverableApp["category"], tags: string[]): DiscoverableApp {
  return {
    id,
    bot_id: `9${id}`,
    name,
    description: "",
    category,
    tags,
    icon_url: null,
    banner_url: null,
    guild_count: 0,
    command_count: 0,
    verified: false,
    can_install: false,
  };
}

function channel(value: number): number {
  const scaled = value / 255;
  return scaled <= 0.03928 ? scaled / 12.92 : ((scaled + 0.055) / 1.055) ** 2.4;
}

type Rgba = [number, number, number, number];

function parseColor(raw: string): Rgba {
  const text = raw.trim();
  const hex = /^#([0-9a-f]{6})$/i.exec(text);
  if (hex !== null) {
    const value = Number.parseInt(hex[1], 16);
    return [(value >> 16) & 255, (value >> 8) & 255, value & 255, 1];
  }
  const rgba = /^rgba?\(\s*(\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\s*\)$/i.exec(text);
  assert.ok(rgba !== null, `colour ${text}`);
  return [Number(rgba[1]), Number(rgba[2]), Number(rgba[3]), rgba[4] === undefined ? 1 : Number(rgba[4])];
}

function over(top: Rgba, base: Rgba): Rgba {
  const alpha = top[3];
  return [
    top[0] * alpha + base[0] * (1 - alpha),
    top[1] * alpha + base[1] * (1 - alpha),
    top[2] * alpha + base[2] * (1 - alpha),
    1,
  ];
}

function luminance(color: Rgba): number {
  return 0.2126 * channel(color[0]) + 0.7152 * channel(color[1]) + 0.0722 * channel(color[2]);
}

function contrast(left: Rgba, right: Rgba): number {
  const [light, dark] = [luminance(left), luminance(right)].sort((a, b) => b - a);
  return (light + 0.05) / (dark + 0.05);
}

function token(theme: string, name: string): string {
  const match = new RegExp(`--${name}:\\s*([^;]+);`).exec(theme);
  assert.ok(match !== null, name);
  return match[1].trim();
}

test("the discover hub offers servers and applications with categories the server knows", () => {
  assert.deepEqual(
    DISCOVER_SECTIONS.map((entry) => entry.label),
    ["Applications", "Serveurs"],
  );
  assert.deepEqual(
    DISCOVER_TABS.map((entry) => entry.label),
    ["Accueil", "Gaming", "Musique", "Divertissement", "Science et technologie", "Éducation", "Pôles étudiants"],
  );
  assert.deepEqual(
    APP_DISCOVER_TABS.map((entry) => entry.label),
    ["En ce moment", "Jeux", "Divertissements", "Modération et Outils", "Social", "Services"],
  );
  const proto = source("../../../../crates/rcord-proto/src/discovery.rs");
  const migration = source("../../../../crates/rcord-db/migrations/0041_j42_discover_hub.sql");
  for (const entry of DISCOVER_TABS.filter((tab) => tab.id !== "home")) {
    assert.ok(proto.includes(`=> "${entry.id}"`), entry.id);
    assert.ok(migration.includes(`'${entry.id}'`), entry.id);
  }
  for (const entry of APP_DISCOVER_TABS.filter((tab) => tab.id !== "now")) {
    assert.ok(proto.includes(`=> "${entry.id}"`), entry.id);
    assert.ok(proto.includes(`=> "${entry.label}"`), entry.label);
    assert.ok(migration.includes(`'${entry.id}'`), entry.id);
  }
  for (const entry of [...DISCOVER_SECTIONS, ...DISCOVER_TABS, ...APP_DISCOVER_TABS]) {
    assert.ok(entry.icon in ICONS, entry.icon);
  }
  assert.equal(DISCOVER_HERO.servers.title, "TROUVEZ VOTRE COMMUNAUTÉ SUR RCORD");
  assert.equal(DISCOVER_HERO.applications.title, "TROUVEZ DES CHOSES À FAIRE ENSEMBLE");
  assert.equal(discoverQuery("now", ""), "");
  assert.equal(discoverQuery("moderation_tools", " anti spam "), "?category=moderation_tools&q=anti+spam");
  assert.equal(discoverQuery("student_hubs", ""), "?category=student_hubs");
  assert.equal(appCategoryLabel(null), "Application");
  assert.equal(appCategoryLabel("services"), "Services");
});

test("search filters the loaded cards instantly on names, descriptions and tags", () => {
  const guilds = [
    guild("1", "Arène des Pixels", "gaming", "Tournois du soir"),
    guild("2", "Campus Nord", "student_hubs", "Le pôle des étudiants"),
    guild("3", "Chorale", "music"),
  ];
  assert.deepEqual(filterGuilds(guilds, "home", "").map((entry) => entry.id), ["1", "2", "3"]);
  assert.deepEqual(filterGuilds(guilds, "home", "  TOURNOIS ").map((entry) => entry.id), ["1"]);
  assert.deepEqual(filterGuilds(guilds, "student_hubs", "").map((entry) => entry.id), ["2"]);
  assert.deepEqual(filterGuilds(guilds, "music", "pôle"), []);
  const apps = [
    application("10", "Quiz Party", "games", ["Quiz", "Classements"]),
    application("11", "Garde", "moderation_tools", ["Anti-spam"]),
  ];
  assert.deepEqual(filterApps(apps, "now", "classe").map((entry) => entry.id), ["10"]);
  assert.deepEqual(filterApps(apps, "moderation_tools", "").map((entry) => entry.id), ["11"]);
  assert.deepEqual(filterApps(apps, "games", "anti"), []);
});

test("cards are read defensively and keep a stable harmonious tone", () => {
  const apps = readDiscoverableApps([
    {
      id: "10",
      bot_id: "90",
      name: "Quiz Party",
      category: "games",
      tags: ["Quiz", 4, "Classements"],
      verified: true,
      can_install: true,
      guild_count: 3,
    },
    { id: "11", name: "Sans robot" },
    { id: "12", bot_id: "92", name: "Inconnue", category: "casino" },
    null,
  ]);
  assert.equal(apps.length, 2);
  assert.deepEqual(apps[0].tags, ["Quiz", "Classements"]);
  assert.equal(apps[0].verified, true);
  assert.equal(apps[0].can_install, true);
  assert.equal(apps[1].category, null);
  assert.equal(apps[1].can_install, false);
  const guilds = readDiscoverable([{ id: "5", name: "Campus", category: "student_hubs", verified: true }]);
  assert.equal(guilds[0].category, "student_hubs");
  assert.equal(guilds[0].verified, true);
  for (const id of ["1", "42", "1234567890123", ""]) {
    const tone = bannerTone(id);
    assert.ok(Number.isInteger(tone) && tone >= 0 && tone < BANNER_TONES, id);
    assert.equal(bannerTone(id), tone);
  }
  assert.ok(new Set(["1", "2", "3", "4", "5", "6", "7", "8"].map(bannerTone)).size > 1);
});

test("application tags are trimmed, deduplicated and bounded like the server does", () => {
  assert.deepEqual(cleanTags([" Quiz  musical ", "quiz MUSICAL", "", "Classements"]), {
    tags: ["Quiz musical", "Classements"],
    problem: null,
  });
  assert.ok(cleanTags(["a"]).problem !== null);
  assert.ok(cleanTags(["x".repeat(25)]).problem !== null);
  assert.ok(cleanTags(["un", "deux", "trois", "quatre"]).problem !== null);
  const proto = source("../../../../crates/rcord-proto/src/discovery.rs");
  assert.ok(proto.includes("pub const APP_TAGS_MAX: usize = 3;"));
  assert.ok(proto.includes("pub const APP_TAG_MAX_CHARS: usize = 24;"));
});

test("the cinema bars hide after 3 s of stillness unless a control is hovered or a menu is open", () => {
  assert.equal(CINEMA_IDLE_MS, 3000);
  const clock = new FakeClock();
  const changes: boolean[] = [];
  let menuOpen = false;
  const timer = new IdleTimer(CINEMA_IDLE_MS, (idle) => changes.push(idle), clock, () => !menuOpen);
  timer.wake();
  clock.advance(2999);
  assert.equal(timer.isIdle, false);
  clock.advance(1);
  assert.equal(timer.isIdle, true);
  timer.wake();
  assert.equal(timer.isIdle, false);
  timer.hold("pill", true);
  clock.advance(10_000);
  assert.equal(timer.isIdle, false, "hovering the pill keeps the bars");
  timer.hold("pill", false);
  clock.advance(3000);
  assert.equal(timer.isIdle, true);
  timer.wake();
  menuOpen = true;
  clock.advance(7_500);
  assert.equal(timer.isIdle, false, "an open menu keeps the bars");
  menuOpen = false;
  clock.advance(3000);
  assert.equal(timer.isIdle, true);
  timer.hold("unknown", false);
  assert.equal(timer.isIdle, true, "releasing a hold that was never taken changes nothing");
  timer.dispose();
  timer.wake();
  timer.dispose();
  clock.advance(10_000);
  assert.equal(timer.isIdle, false);
  assert.deepEqual(changes, [true, false, true, false, true, false]);
});

test("a still pointer is not a movement and the badge reads the measured quality", () => {
  assert.equal(pointerMoved(null, { x: 4, y: 4 }), true);
  assert.equal(pointerMoved({ x: 4, y: 4 }, { x: 4.4, y: 3.7 }), false);
  assert.equal(pointerMoved({ x: 4, y: 4 }, { x: 5, y: 4 }), true);
  assert.equal(qualityBadge(1920, 1080, 59.7), "1080p · 60 FPS");
  assert.equal(qualityBadge(1280, 720, null), "720p");
  assert.equal(qualityBadge(1280, 718, 30), "720p · 30 FPS");
  assert.equal(qualityBadge(720, 1280, 24), "720p · 24 FPS");
  assert.equal(qualityBadge(640, 400, 15), "400p · 15 FPS");
  assert.equal(qualityBadge(null, null, 60), null);
  assert.equal(qualityBadge(1280, 0, 60), null);
  assert.equal(nominalHeight(1077), 1080);
  assert.equal(nominalHeight(1000), 1000);
  assert.equal(streamTitle("screen", "Alice"), "Écran de Alice");
  assert.equal(streamTitle("camera", "Bob"), "Caméra de Bob");
});

test("the participant strip remembers its state even without storage", () => {
  assert.equal(readStripOpen(() => null), true);
  assert.equal(readStripOpen(() => "0"), false);
  assert.equal(
    readStripOpen(() => {
      throw new Error("blocked");
    }),
    true,
  );
  const written: string[] = [];
  writeStripOpen((value) => written.push(value), false);
  writeStripOpen((value) => written.push(value), true);
  assert.deepEqual(written, ["0", "1"]);
  assert.doesNotThrow(() =>
    writeStripOpen(() => {
      throw new Error("quota");
    }, true),
  );
});

test("discover and cinema tokens exist for every theme with at least 4.5:1 for their text", () => {
  const theme = source("../src/theme.css");
  const shared = theme.slice(theme.indexOf(":where(:root) {"), theme.indexOf("}", theme.indexOf(":where(:root) {")));
  for (const name of [
    "rcord-discover-hero-start",
    "rcord-discover-hero-end",
    "rcord-discover-hero-glow",
    "rcord-discover-hero-text",
    "rcord-discover-hero-muted",
    "rcord-discover-verified",
    "rcord-discover-tone-0",
    "rcord-discover-tone-5",
    "rcord-stage-pill",
    "rcord-stage-live",
    "rcord-stage-leave",
    "rcord-stage-top-gradient",
  ]) {
    assert.ok(shared.includes(`--${name}:`), name);
  }
  const blocks = theme.match(/:where\(:root\[data-theme="[a-z_]+"\]\) \{[^}]*\}/g) ?? [];
  assert.ok(blocks.length >= 5, "theme blocks");
  for (const block of blocks) {
    assert.ok(!block.includes("--rcord-discover-"), "no theme hides the shared discover tokens");
  }
  const glow = parseColor(token(shared, "rcord-discover-hero-glow"));
  for (const stop of ["rcord-discover-hero-start", "rcord-discover-hero-end"]) {
    const base = parseColor(token(shared, stop));
    const lightest = over(glow, base);
    for (const ink of ["rcord-discover-hero-text", "rcord-discover-hero-muted"]) {
      const ratio = contrast(parseColor(token(shared, ink)), lightest);
      assert.ok(ratio >= 4.5, `${ink} on ${stop}: ${ratio.toFixed(2)}`);
    }
  }
  for (const [ink, ground] of [
    ["rcord-discover-verified-text", "rcord-discover-verified"],
    ["rcord-stage-live-text", "rcord-stage-live"],
    ["rcord-stage-leave-text", "rcord-stage-leave"],
    ["rcord-stage-leave-text", "rcord-stage-leave-hover"],
  ]) {
    const ratio = contrast(parseColor(token(shared, ink)), parseColor(token(shared, ground)));
    assert.ok(ratio >= 4.5, `${ink} on ${ground}: ${ratio.toFixed(2)}`);
  }
  const stage = parseColor(token(theme, "rcord-surface-stage"));
  const pill = over(parseColor(token(shared, "rcord-stage-pill")), stage);
  assert.ok(contrast(parseColor(token(shared, "rcord-stage-text")), pill) >= 4.5);
  for (const ink of ["rcord-stage-text-muted", "rcord-stage-success", "rcord-stage-warning", "rcord-stage-danger"]) {
    const ratio = contrast(parseColor(token(shared, ink)), stage);
    assert.ok(ratio >= 4.5, `${ink} on the stage: ${ratio.toFixed(2)}`);
  }
});

test("every discover text pair reaches 4.5:1 in each of the six themes", () => {
  const theme = source("../src/theme.css");
  const blockOf = (selector: string): string => {
    const start = theme.indexOf(selector);
    assert.ok(start >= 0, selector);
    return theme.slice(start, theme.indexOf("}", start));
  };
  const base = blockOf(':where(:root, :root[data-theme="dark"]) {');
  const themes: Record<string, string> = { dark: "" };
  for (const name of ["light", "midnight_obsidian", "abyssal_cyan", "crimson_eclipse", "emerald_forest"]) {
    themes[name] = blockOf(`:where(:root[data-theme="${name}"]) {`);
  }
  const lookup = (block: string, name: string): string | null => {
    const match = new RegExp(`--${name}:\\s*([^;]+);`).exec(block);
    return match === null ? null : match[1].trim();
  };
  const resolve = (block: string, name: string, depth = 0): string => {
    assert.ok(depth < 5, name);
    const raw = lookup(block, name) ?? lookup(base, name);
    assert.ok(raw !== null, name);
    const alias = /^var\(--([a-z0-9-]+)\)$/.exec(raw);
    return alias === null ? raw : resolve(block, alias[1], depth + 1);
  };
  const pairs: Array<[string, string, string?]> = [
    ["rcord-text-muted", "rcord-bg-primary"],
    ["rcord-text-strong", "rcord-bg-primary"],
    ["rcord-text-strong", "rcord-bg-hover"],
    ["rcord-text-strong", "rcord-bg-selected-strong"],
    ["rcord-text-strong", "rcord-surface-raised"],
    ["rcord-text-muted", "rcord-surface-raised"],
    ["rcord-text-muted", "rcord-bg-hover"],
    ["rcord-text-muted", "rcord-surface-inset"],
    ["rcord-text-strong", "rcord-surface-inset"],
    ["rcord-text-strong", "rcord-bg-accent-soft", "rcord-surface-raised"],
    ["rcord-text-strong", "rcord-bg-accent-soft", "rcord-bg-hover"],
    ["rcord-text-accent", "rcord-surface-raised"],
    ["rcord-text-normal", "rcord-surface-raised"],
    ["rcord-text-muted", "rcord-surface-sidebar"],
    ["rcord-text-strong", "rcord-bg-selected"],
  ];
  for (const [name, block] of Object.entries(themes)) {
    for (const [ink, ground, under] of pairs) {
      const surface = parseColor(resolve(block, ground));
      const backdrop = under === undefined ? surface : over(surface, parseColor(resolve(block, under)));
      const ratio = contrast(parseColor(resolve(block, ink)), backdrop);
      assert.ok(ratio >= 4.5, `${name}: ${ink} on ${ground}${under ? ` over ${under}` : ""} = ${ratio.toFixed(2)}`);
    }
  }
});

test("the new views stay out of the startup bundle and respect the CSP", () => {
  const app = source("../src/App.svelte");
  assert.ok(app.includes('import("./components/StreamMiniPlayer.svelte")'));
  assert.ok(app.includes('import("./components/DiscoverSidebar.svelte")'));
  assert.ok(app.includes('import("./components/DiscoverView.svelte")'));
  for (const name of ["StreamMiniPlayer", "DiscoverSidebar", "DiscoverView", "CinemaStage", "StageParticipants", "DiscoverDetails"]) {
    assert.ok(!new RegExp(`import ${name} from`).test(app), name);
  }
  const dock = source("../src/lib/voiceDock.ts");
  assert.ok(!dock.includes("./cinema"), "the dock module does not pull the cinema helpers");
  for (const file of [
    "../src/components/DiscoverView.svelte",
    "../src/components/DiscoverSidebar.svelte",
    "../src/components/DiscoverDetails.svelte",
    "../src/components/CinemaStage.svelte",
    "../src/components/StageParticipants.svelte",
    "../src/components/StreamMiniPlayer.svelte",
    "../src/components/VoiceStage.svelte",
    "../src/components/StreamViewer.svelte",
    "../src/components/settings/AppDiscoverySettings.svelte",
  ]) {
    const text = source(file);
    assert.ok(!/\sstyle="/.test(text), `${file}: style attribute`);
    assert.ok(!text.includes("{@html"), `${file}: raw html`);
    assert.ok(!/<!--/.test(text), `${file}: comment`);
    assert.ok(!/(^|\s)\/\/\s/m.test(text.replace(/https?:\/\//g, "")), `${file}: line comment`);
  }
  const cinema = source("../src/components/CinemaStage.svelte");
  assert.ok(cinema.includes("screen.toggle(root)"), "fullscreen targets the cinema container");
  assert.ok(source("../src/lib/fullscreen.ts").includes("requestFullscreen"), "the shared switch asks the browser first");
  assert.ok(!/video[^\n]*requestFullscreen/.test(source("../src/components/VoiceStage.svelte")));
  assert.ok(cinema.includes('"fullscreenchange"'));
});
