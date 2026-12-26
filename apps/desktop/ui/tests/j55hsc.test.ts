import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import {
  WINDOWS_AUDIO_TIPS,
  classifyShareFailure,
  displayMediaOptions,
  failureLine,
  isAudioFailure,
  retriedFailureKind,
  shareFailureText,
  shouldRetryMinimal,
} from "../src/lib/shareAudio.ts";
import { ShareFailureRoute } from "../src/lib/shareFailures.ts";

function source(path: string): string {
  return readFileSync(new URL(path, import.meta.url), "utf8");
}

const VIDEO = { width: { ideal: 1920 }, height: { ideal: 1080 }, frameRate: { ideal: 30, max: 30 } };

test("a NotReadableError on the system sound reads as a Windows block, with no second picker", () => {
  assert.equal(classifyShareFailure("NotReadableError", true), "audio_blocked");
  assert.equal(classifyShareFailure("NotReadableError", false), "source");
  assert.equal(shouldRetryMinimal("NotReadableError", true, "advanced"), false);
  assert.equal(shouldRetryMinimal("OverconstrainedError", true, "advanced"), true);
  const text = shareFailureText("audio_blocked");
  assert.match(text, /^Windows a bloqué le son de cette source/);
  assert.match(text, /sans le son/);
  assert.equal(text.length < 200, true);
  assert.equal(isAudioFailure("audio_blocked"), true);
  assert.equal(isAudioFailure("audio"), true);
  assert.equal(isAudioFailure("denied"), false);
  assert.equal(isAudioFailure(null), false);
});

test("the cause of the first failure survives a cancelled or failed retry", () => {
  assert.equal(retriedFailureKind("OverconstrainedError", "NotAllowedError", true), "audio");
  assert.equal(retriedFailureKind("OverconstrainedError", "NotReadableError", true), "audio_blocked");
  assert.equal(retriedFailureKind("TypeError", "NotFoundError", true), "source");
  assert.equal(retriedFailureKind("NotReadableError", "NotAllowedError", true), "audio_blocked");
  assert.equal(retriedFailureKind("OverconstrainedError", "AbortError", true), "audio");
});

test("the Windows tips name the 48 kHz stereo output, exclusive mode, spatial sound and hands-free Bluetooth", () => {
  const tips = WINDOWS_AUDIO_TIPS.join(" ");
  assert.match(tips, /48 000 Hz/);
  assert.match(tips, /mode exclusif/);
  assert.match(tips, /son spatial/);
  assert.match(tips, /mains libres/);
  assert.equal(WINDOWS_AUDIO_TIPS.length, 3);
});

test("getDisplayMedia asks for sound without any processing constraint and can target a window", () => {
  const advanced = displayMediaOptions(VIDEO, true, "advanced", "window", true);
  assert.deepEqual(advanced.audio, { restrictOwnAudio: true });
  assert.deepEqual(advanced.video, { ...VIDEO, displaySurface: "window" });
  assert.equal(advanced.systemAudio, "include");
  assert.equal(advanced.windowAudio, "window");
  const minimal = displayMediaOptions(VIDEO, true, "minimal", "window", true);
  assert.deepEqual(minimal, { video: { ...VIDEO, displaySurface: "window" }, audio: { restrictOwnAudio: true }, selfBrowserSurface: "exclude" });
  const rtc = source("../src/lib/webrtc.ts");
  assert.equal(/audio:\s*\{/.test(rtc.slice(rtc.indexOf("export async function captureScreen"))), false);
});

test("the raw failure is logged with its name and a bounded message only", () => {
  const line = failureLine("premier essai", { name: "NotReadableError", message: "Could not start audio source" });
  assert.equal(line, "Partage d'écran (premier essai) : NotReadableError — Could not start audio source");
  const long = failureLine("essai minimal", { name: "TypeError", message: `a\n${"b".repeat(400)}` });
  assert.equal(long.length < 260, true);
  assert.equal(long.includes("\n"), false);
  assert.equal(failureLine("premier essai", "boom"), "Partage d'écran (premier essai) : Error");
  const rtc = source("../src/lib/webrtc.ts");
  assert.match(rtc, /console\.warn\(failureLine\("premier essai", failure\)\)/);
  assert.match(rtc, /console\.warn\(failureLine\("essai minimal", second\)\)/);
});

test("a failure goes to the open picker only, and to the banner when no picker is open", () => {
  const route = new ShareFailureRoute();
  assert.equal(route.route({ text: "a", kind: "audio" }), "banner");
  assert.equal(route.take(), null);
  const release = route.hold();
  assert.equal(route.holding(), true);
  assert.equal(route.route({ text: "b", kind: "audio_blocked" }), "picker");
  assert.deepEqual(route.take(), { text: "b", kind: "audio_blocked" });
  assert.equal(route.take(), null);
  route.route({ text: "c", kind: null });
  release();
  release();
  assert.equal(route.holding(), false);
  assert.equal(route.take(), null);
  assert.equal(route.route({ text: "d", kind: null }), "banner");
  const first = route.hold();
  const second = route.hold();
  first();
  assert.equal(route.route({ text: "e", kind: null }), "picker");
  second();
  assert.equal(route.holding(), false);
});

test("the voice session writes app.error only when no picker holds the failure, and the picker reads its own copy", () => {
  const session = source("../src/lib/voiceSession.ts");
  assert.match(session, /if \(shareFailures\.route\(\{ text, kind: shareFailureKind \}\) === "picker"\) \{\n    return;\n  \}/);
  assert.match(session, /noteBroadcastError\("Rejoignez un salon vocal avant de diffuser"\)/);
  const modal = source("../src/components/ScreenPickerModal.svelte");
  assert.match(modal, /const release = holdShareFailures\(\);/);
  assert.match(modal, /const held = takeShareFailure\(\);/);
  assert.equal(modal.includes("$app.error"), false);
  assert.match(modal, /data-testid="screen-picker-retry-window"/);
  assert.match(modal, /data-testid="screen-picker-retry-tab"/);
  assert.match(modal, /data-testid="screen-picker-retry-silent"/);
  assert.match(modal, /data-testid="screen-picker-windows-tips"/);
  assert.equal(modal.includes("Si elle échoue pour une fenêtre"), false);
  assert.match(modal, /essayez-en une autre : une fenêtre, un onglet ou l'écran entier/);
});

const COSMETICS = new URL("../public/assets/cosmetics/", import.meta.url);

test("every published cosmetic id survives and the new ones follow the id rule", async () => {
  const { DECORATION_ITEMS, EFFECT_ITEMS, NAMEPLATE_ITEMS } = await import("../src/lib/cosmetics.ts");
  const kept = {
    decorations: ["gold", "aurora", "sakura", "frost", "neon", "stellar", "ember", "ocean", "wings", "ivy", "nebula", "crest"],
    effects: ["borealis", "starfall", "embers", "crystals", "spectral", "golden_mist"],
    plates: ["dusk", "lagoon", "forest", "ember", "aurora", "sakura", "cosmos", "slate"],
  };
  const ids = {
    decorations: DECORATION_ITEMS.map((item) => item.id),
    effects: EFFECT_ITEMS.map((item) => item.id),
    plates: NAMEPLATE_ITEMS.map((item) => item.id),
  };
  for (const [kind, list] of Object.entries(kept)) {
    const current = ids[kind as keyof typeof ids];
    assert.deepEqual(current.slice(0, list.length), list, kind);
    assert.equal(new Set(current).size, current.length, kind);
    for (const id of current) {
      assert.match(id, /^[a-z][a-z_]{0,31}$/, id);
    }
  }
  assert.equal(ids.decorations.length - kept.decorations.length, 14);
  assert.equal(ids.effects.length - kept.effects.length, 6);
  assert.equal(ids.plates.length - kept.plates.length, 4);
});

test("decorations keep a safe margin inside their 120 box and leave the face clear", async () => {
  const { DECORATION_ITEMS } = await import("../src/lib/cosmetics.ts");
  const { DECORATION_SCALE } = await import("../src/lib/cosmeticIds.ts");
  assert.equal(DECORATION_SCALE, 1.25);
  const theme = readFileSync(new URL("../src/theme.css", import.meta.url), "utf8");
  assert.match(theme, /--rcord-decoration-scale: 125%;/);
  const rule = theme.slice(theme.indexOf(".rcord-decoration {"), theme.indexOf("}", theme.indexOf(".rcord-decoration {")));
  for (const part of ["top: 50%", "left: 50%", "transform: translate(-50%, -50%)", "width: var(--rcord-decoration-scale)", "pointer-events: none"]) {
    assert.ok(rule.includes(part), part);
  }
  for (const item of DECORATION_ITEMS) {
    for (const variant of [".svg", ".still.svg"]) {
      const svg = readFileSync(new URL(`decorations/${item.id}${variant}`, COSMETICS), "utf8");
      assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 120 120" width="120" height="120">/, item.id);
      if (variant === ".still.svg") {
        assert.doesNotMatch(svg, /<animate/, item.id);
      }
    }
  }
  const generator = readFileSync(new URL("../scripts/cosmetics.mjs", import.meta.url), "utf8");
  assert.match(generator, /const FACE = 48;/);
  assert.match(generator, /const SAFE = 57\.5;/);
});

test("each nameplate paints only the colours its contrast veil was computed for", async () => {
  const { NAMEPLATE_ITEMS } = await import("../src/lib/cosmetics.ts");
  for (const item of NAMEPLATE_ITEMS) {
    const svg = readFileSync(new URL(`nameplates/${item.id}.svg`, COSMETICS), "utf8");
    const used = new Set([...svg.matchAll(/#[0-9a-f]{6}/gi)].map((match) => match[0].toLowerCase()));
    for (const color of used) {
      assert.ok(item.colors.includes(color), `${item.id} paints ${color}`);
    }
  }
  const list = source("../src/components/MemberList.svelte");
  assert.equal(list.includes('class="plate-veil"'), false);
  assert.match(list, /\.member\.plated \.text \{[^}]*color-mix\(in srgb, var\(--surface-sidebar\) calc\(var\(--plate-veil\) \* 100%\), transparent\)/);
  assert.equal(/\.plate \{[^}]*mask-image/.test(list), false);
  const editor = source("../src/components/settings/CosmeticsEditor.svelte");
  assert.equal(editor.includes('class="plate-veil"'), false);
  assert.match(editor, /\.row-preview\.plated \.row-name \{/);
  const popout = source("../src/components/MemberPopout.svelte");
  assert.match(popout, /class:veiled=\{palette === null && effectArt !== null\}/);
});

test("effects freeze in their still variant and new effects ship both files", async () => {
  const { EFFECT_ITEMS } = await import("../src/lib/cosmetics.ts");
  for (const item of EFFECT_ITEMS) {
    const moving = readFileSync(new URL(`effects/${item.id}.svg`, COSMETICS), "utf8");
    const still = readFileSync(new URL(`effects/${item.id}.still.svg`, COSMETICS), "utf8");
    assert.match(moving, /<animate/, item.id);
    assert.doesNotMatch(still, /<animate/, item.id);
    assert.ok(moving.length < 40_000, `${item.id} ${moving.length}`);
  }
});

test("badges keep keyboard focus visible and never keep a ring after a mouse click", () => {
  const badge = source("../src/components/RcordBadge.svelte");
  assert.match(badge, /onmousedown=\{keepFocus\}/);
  assert.match(badge, /function keepFocus\(event: MouseEvent\): void \{\n    event\.preventDefault\(\);/);
  assert.match(badge, /\.rcord-badge:focus \{\n    outline: none;/);
  assert.match(badge, /\.rcord-badge:focus-visible \{\n    outline: 2px solid var\(--rcord-focus-ring\);/);
  assert.equal(/polygon|hexagon/i.test(badge), false);
  for (const file of ["../src/components/MemberPopout.svelte", "../src/components/FullProfileModal.svelte"]) {
    const text = source(file);
    assert.equal(/:focus\s*\{[^}]*outline:\s*(?!none)/.test(text), false, file);
  }
});

const SOUND_DIR = new URL("../public/assets/sounds/", import.meta.url);
const SHORT_SOUNDS = [
  "voice.ptt_on", "voice.ptt_off", "chat.message", "chat.mention", "game.countdown_tick", "game.timer_low",
  "connect4.hover", "codenames.mark", "petitbac.vote", "trivia.lock",
];
const JINGLE_SOUNDS = [
  "game.win", "game.lose", "game.draw", "game.podium", "chess.game_end", "connect4.win_line",
  "connect4.round_end", "poker.pot_win", "poker.eliminated", "trivia.leaderboard",
  "sketch.round_clear", "codenames.assassin", "petitbac.round_score",
];
const CUSTOM_CAPS: Readonly<Record<string, number>> = {
  "call.incoming": 4950,
  "voice.join_self": 1550,
  "voice.join_other": 1550,
  "voice.leave_self": 1150,
  "voice.leave_other": 1150,
  "voice.mute": 1100,
  "voice.unmute": 1150,
  "voice.deafen": 1150,
  "voice.undeafen": 900,
  "stream.start": 950,
  "stream.stop": 800,
  "stream.watch_start": 900,
  "stream.watch_stop": 900,
};

function expectedCap(id: string): number {
  const custom = CUSTOM_CAPS[id];
  if (custom !== undefined) {
    return custom;
  }
  if (id === "call.outgoing") {
    return 2600;
  }
  if (JINGLE_SOUNDS.includes(id)) {
    return 1200;
  }
  return SHORT_SOUNDS.includes(id) ? 250 : 450;
}

function webmMs(file: Buffer): number {
  for (let index = 0; index < file.length - 10; index += 1) {
    if (file[index] === 0x44 && file[index + 1] === 0x89) {
      const size = (file[index + 2] ?? 0) & 0x7f;
      return size === 4 ? file.readFloatBE(index + 3) : file.readDoubleBE(index + 3);
    }
  }
  return Number.POSITIVE_INFINITY;
}

function m4aMs(file: Buffer): number {
  const at = file.indexOf(Buffer.from("mvhd"));
  assert.ok(at > 0);
  const wide = file[at + 4] === 1;
  const scale = wide ? file.readUInt32BE(at + 24) : file.readUInt32BE(at + 16);
  const length = wide ? Number(file.readBigUInt64BE(at + 28)) : file.readUInt32BE(at + 20);
  return (length / scale) * 1000;
}

test("every sound stays under the cap of its class in both formats, read from the containers", async () => {
  const { SOUND_MANIFEST } = await import("../src/lib/audio/soundManifest.ts");
  const catalog = source("../src/lib/audio/soundCatalog.ts");
  assert.match(catalog, /SOUND_FORMATS = \["webm", "m4a"\] as const;/);
  const python = readFileSync(new URL("../../../../tools/sounds/catalog.py", import.meta.url), "utf8");
  for (const line of [
    "SHORT_MS = 250",
    "MEDIUM_MS = 450",
    "JINGLE_MS = 1200",
    "LOOP_MS = 2600",
    "CUSTOM_LUFS = -18.0",
    "SYNTH_LUFS = -19.0",
    "SYNTH_JINGLE_LUFS = -17.0",
    "GAME_LUFS = -16.0",
  ]) {
    assert.ok(python.includes(line), line);
  }
  for (const [id, cap] of Object.entries(CUSTOM_CAPS)) {
    assert.match(python, new RegExp(`"${id.replace(".", "\\.")}": Custom\\("[a-z_]+\\.(mp3|m4a)", ${cap}\\)`), id);
  }
  const dsp = readFileSync(new URL("../../../../tools/sounds/dsp.py", import.meta.url), "utf8");
  assert.ok(dsp.includes("FADE_IN_S = 0.005") && dsp.includes("FADE_OUT_S = 0.012") && dsp.includes("CUSTOM_FADE_S = 0.005"));
  const ids = Object.keys(SOUND_MANIFEST);
  assert.equal(ids.length, 91);
  for (const id of [...SHORT_SOUNDS, ...JINGLE_SOUNDS, ...Object.keys(CUSTOM_CAPS)]) {
    assert.ok(ids.includes(id), id);
  }
  for (const id of ids) {
    const { ms, cap } = SOUND_MANIFEST[id as keyof typeof SOUND_MANIFEST];
    assert.equal(cap, expectedCap(id), id);
    assert.ok(ms > 20 && ms <= cap, `${id} ${ms}/${cap}`);
    const webm = readFileSync(new URL(`${id}.webm`, SOUND_DIR));
    const m4a = readFileSync(new URL(`${id}.m4a`, SOUND_DIR));
    assert.ok(webmMs(webm) <= cap, `${id}.webm ${webmMs(webm)}`);
    assert.ok(m4aMs(m4a) <= cap, `${id}.m4a ${m4aMs(m4a)}`);
    assert.ok(Math.abs(m4aMs(m4a) - ms) < 30, `${id} ${m4aMs(m4a)} vs ${ms}`);
  }
});

test("every sound comes from a vendored Kenney file, a custom file or the synthesizer, and nothing names ElevenLabs", async () => {
  const { SOUND_MANIFEST } = await import("../src/lib/audio/soundManifest.ts");
  const packs = ["casino", "rpg"];
  const tools = new URL("../../../../tools/sounds/", import.meta.url);
  const dsp = readFileSync(new URL("dsp.py", tools), "utf8");
  for (const [id, entry] of Object.entries(SOUND_MANIFEST)) {
    const [origin = "", name = ""] = entry.source.split("/");
    if (origin === "custom") {
      assert.ok(existsSync(new URL(`custom/${name}`, tools)), entry.source);
    } else if (origin === "synth") {
      assert.ok(dsp.includes(`"${name}": ${name},`), `${id} ${entry.source}`);
    } else {
      assert.ok(packs.includes(origin), id);
      assert.ok(existsSync(new URL(`sources/${entry.source}.ogg`, tools)), entry.source);
    }
  }
  for (const pack of packs) {
    assert.match(readFileSync(new URL(`sources/${pack}/LICENSE.txt`, tools), "utf8"), /CC0|Creative Commons Zero/, pack);
  }
  for (const gone of ["interface", "jingles"]) {
    assert.equal(existsSync(new URL(`sources/${gone}/`, tools)), false, gone);
  }
  const credits = readFileSync(new URL("CREDITS.md", SOUND_DIR), "utf8");
  for (const sha of [
    "f36250766ac5bc378c13708ddf12a23a8e54a3251f8d482c7536e51b5dbafa18",
    "3ae398ad63e293f9c450bda22d5d81c3af69c74df66fc1400f33c012c0bbc231",
  ]) {
    assert.ok(credits.includes(sha), sha);
  }
  for (const sha of [
    "f2193d072726d6758a5f7871b2dcc54dcce0d5c35c6f0a62f92549b327c81232",
    "be324b6cf26e35c95c2a344569a2470512819d0246cc81328bef3499de3682e5",
  ]) {
    assert.equal(credits.includes(sha), false, sha);
  }
  for (const file of readdirSync(new URL("custom/", tools))) {
    const digest = createHash("sha256").update(readFileSync(new URL(`custom/${file}`, tools))).digest("hex");
    assert.ok(credits.includes(`| \`custom/${file}\` | \`${digest}\` |`), file);
  }
  const listed = readdirSync(SOUND_DIR);
  assert.equal(listed.includes("LICENSE-ELEVENLABS.txt"), false);
  for (const file of ["build_sounds.py", "catalog.py", "dsp.py"]) {
    assert.doesNotMatch(readFileSync(new URL(file, tools), "utf8"), /elevenlabs/i, file);
  }
  assert.equal(existsSync(new URL("sources.py", tools)), false);
  assert.equal(existsSync(new URL("recipes.py", tools)), false);
  const catalog = readFileSync(new URL("../../../../tools/sounds/catalog.py", import.meta.url), "utf8");
  assert.doesNotMatch(catalog, /freesound|mixkit|zapsplat/i);
  assert.doesNotMatch(catalog, /"interface"|"jingles"|Layer\("interface"|jingle\(/);
});

test("a themed panel stays at 4.5:1 over every effect colour as well as over the theme gradient", async () => {
  const { AA_BODY, gradientSamples, mix, rgbOf, themedPalette, worstRatio } = await import("../src/lib/contrast.ts");
  const { EFFECT_ITEMS, THEME_PRESETS, effectColors } = await import("../src/lib/cosmetics.ts");
  for (const preset of THEME_PRESETS) {
    for (const effect of EFFECT_ITEMS) {
      const over = effectColors(effect.id);
      assert.equal(over.length, effect.colors.length, effect.id);
      const palette = themedPalette(preset.primary, preset.accent, over);
      const parsed = /rgba\((\d+), (\d+), (\d+), ([\d.]+)\)/.exec(palette.panel);
      assert.ok(parsed !== null, palette.panel);
      const veil = [Number(parsed[1]), Number(parsed[2]), Number(parsed[3])] as const;
      const alpha = Number(parsed[4]);
      const text = rgbOf(Number.parseInt(palette.text.slice(1), 16));
      const behind = [...gradientSamples(preset.primary, preset.accent, 33), ...over].map((sample) => mix(sample, veil, alpha));
      assert.ok(worstRatio(text, behind) >= AA_BODY, `${preset.id} ${effect.id} ${worstRatio(text, behind)}`);
    }
  }
  assert.deepEqual(effectColors("absent"), []);
  for (const file of ["../src/components/MemberPopout.svelte", "../src/components/FullProfileModal.svelte"]) {
    assert.match(source(file), /themedPalette\(theme\.primary, theme\.accent, effectColors\(cosmetics\?\.profile_effect\)\)/, file);
  }
  const editor = source("../src/components/settings/CosmeticsEditor.svelte");
  assert.match(editor, /const over = \$derived\(effectColors\(shown\.profile_effect\)\);/);
  assert.equal(editor.match(/themedPalette\([^)]*\)/g)?.filter((call) => call.endsWith(", over)")).length, 2);
});

test("a voice row is named by its own text so the visible timer never contradicts its accessible name", () => {
  const list = source("../src/components/ChannelList.svelte");
  assert.match(list, /aria-label=\{voice\s+\? undefined\s+:/);
  assert.doesNotMatch(list, /aria-label=\{voice\s+\? `/);
  const kind = list.indexOf('<span class="sr-only">{`${channel.stage ? "Conférence" : generator ? "Rejoindre pour créer" : "Salon vocal"}');
  const name = list.indexOf('<span class="channel-name">{channel.name}</span>');
  const state = list.indexOf('data-testid="voice-row-state"');
  const timer = list.indexOf('data-testid="voice-timer"');
  assert.ok(kind > 0 && kind < name && name < state && state < timer, `${kind} ${name} ${state} ${timer}`);
  assert.match(list, /<span class="timer" aria-hidden="true" data-testid="voice-timer">\{timer\}<\/span>/);
});

test("the browser share explanation becomes a focusable region when the error pushes it into scrolling", () => {
  const picker = source("../src/components/ScreenPickerModal.svelte");
  assert.match(picker, /import \{ focusTrap \} from "\.\.\/lib\/a11y";/);
  assert.match(picker, /import \{ scrollFocus \} from "\.\.\/lib\/scrollFocus";/);
  assert.match(picker, /<div class="ui-dialog-body web" use:scrollFocus=\{"Explications du partage d'écran"\}>/);
});

test("the share failure stacks text, remedies and tips, and scrolls with the browser explanation", () => {
  const picker = source("../src/components/ScreenPickerModal.svelte");
  const body = picker.indexOf('<div class="ui-dialog-body web"');
  const inside = picker.indexOf("{@render shareFailure()}", body);
  const close = picker.indexOf("</div>", inside);
  assert.ok(body > 0 && inside > body && close > inside);
  assert.match(picker, /\{#if native\}\s+\{@render shareFailure\(\)\}\s+\{\/if\}/);
  assert.equal(picker.match(/\{@render shareFailure\(\)\}/g)?.length, 2);
  assert.match(picker, /\.alert \{\s+flex-direction: column;\s+align-items: stretch;/);
  assert.match(picker, /\.web > p \{/);
});
