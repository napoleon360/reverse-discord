import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, relative, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { parse } from "svelte/compiler";
import { channelGlyph } from "../src/lib/channelView.ts";
import { START_ICONS } from "../src/lib/startIcons.ts";

const UI_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const SRC = resolve(UI_ROOT, "src");
const STATIC_IMPORT = /(?:^|[;\n])\s*(import|export)\s+(?!type\b)([^;'"`]*?\s+from\s+)?["']([^"']+)["']/g;

function scriptOf(path: string): string {
  const text = readFileSync(path, "utf8");
  if (!path.endsWith(".svelte")) {
    return text;
  }
  return [...text.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/g)].map((match) => match[1]).join("\n");
}

function resolveImport(from: string, specifier: string): string | null {
  if (!specifier.startsWith(".")) {
    return null;
  }
  const base = resolve(dirname(from), specifier);
  for (const candidate of [base, `${base}.ts`, `${base}.svelte`, resolve(base, "index.ts")]) {
    if (existsSync(candidate) && statSync(candidate).isFile()) {
      return candidate;
    }
  }
  throw new Error(`${relative(UI_ROOT, from)} importe ${specifier}, introuvable`);
}

function staticImports(path: string): string[] {
  const found: string[] = [];
  for (const match of scriptOf(path).matchAll(STATIC_IMPORT)) {
    if (match[1] === "export" && match[2] === undefined) {
      continue;
    }
    const target = resolveImport(path, match[3]);
    if (target !== null && !target.endsWith(".css")) {
      found.push(target);
    }
  }
  return found;
}

function entryModule(): string {
  const page = readFileSync(resolve(UI_ROOT, "index.html"), "utf8");
  const scripts = [...page.matchAll(/<script\b[^>]*\btype="module"[^>]*\bsrc="\/([^"]+)"/g)].map((match) => match[1]);
  assert.equal(scripts.length, 1, "index.html charge un seul module");
  return resolve(UI_ROOT, scripts[0]);
}

function modulesFrom(entry: string): Map<string, string> {
  const reached = new Map<string, string>();
  const pending: [string, string][] = [[entry, "index.html"]];
  while (pending.length > 0) {
    const [file, parent] = pending.pop()!;
    if (reached.has(file)) {
      continue;
    }
    reached.set(file, parent);
    for (const target of staticImports(file)) {
      pending.push([target, file]);
    }
  }
  return reached;
}

function chain(reached: Map<string, string>, file: string): string {
  const steps: string[] = [];
  let current: string | undefined = file;
  while (current !== undefined && current !== "index.html") {
    steps.unshift(relative(SRC, current).replaceAll("\\", "/"));
    current = reached.get(current);
  }
  return steps.join(" → ");
}

const reached = modulesFrom(entryModule());
const at = (path: string): string => resolve(SRC, path);

test("the startup walker follows static imports from main.ts through Svelte scripts", () => {
  for (const path of ["main.ts", "App.svelte", "lib/store.ts", "lib/api.ts", "components/Composer.svelte", "components/MessageList.svelte"]) {
    assert.ok(reached.has(at(path)), `${path} doit être vu au démarrage`);
  }
  assert.ok(!reached.has(at("components/GuildSettings.svelte")), "une fenêtre ouverte par import() reste hors du démarrage");
  assert.ok(reached.size > 50, String(reached.size));
});

test("on-demand API functions never reach the startup chunk", () => {
  for (const path of ["lib/apiExtra.ts", "lib/apiAll.ts"]) {
    assert.ok(existsSync(at(path)), path);
    assert.ok(!reached.has(at(path)), `${path} est importé au démarrage par ${chain(reached, at(path))}`);
  }
});

test("screens moved out of the startup chunk stay on demand", () => {
  for (const path of [
    "components/AppModals.svelte",
    "components/Shortcuts.svelte",
    "lib/keybindEdit.ts",
    "lib/formatAction.ts",
    "lib/formatKeys.ts",
    "lib/stageActions.ts",
    "lib/notificationChoices.ts",
    "lib/overwriteChoice.ts",
    "lib/cosmeticDraft.ts",
    "lib/scrollFocus.ts",
    "lib/transfers.ts",
    "lib/chunkCrypto.ts",
    "lib/transferWorker.ts",
    "components/TransfersPanel.svelte",
    "components/MessageReactions.svelte",
    "components/AppMessageParts.svelte",
    "components/AppRow.svelte",
    "components/ComponentsV2.svelte",
    "lib/layout.ts",
    "lib/robotText.ts",
    "components/ComposerUploads.svelte",
    "lib/sfuApi.ts",
    "lib/sfuStats.ts",
    "lib/videoCodecs.ts",
    "lib/sharePresets.ts",
    "lib/streamQualityPref.ts",
    "components/VoiceStreamStats.svelte",
    "lib/voiceMls.ts",
    "lib/voiceMlsDriver.ts",
    "lib/voiceMlsStatus.ts",
    "lib/mls/rcord_mls_wasm.js",
    "components/VoiceMlsStatus.svelte",
    "components/OsDuckingSettings.svelte",
    "lib/osDucking.ts",
    "components/Icon.svelte",
    "lib/icons.ts",
    "lib/keyCombos.ts",
    "lib/comboMatch.ts",
    "lib/lateScreen.ts",
    "lib/roleColors.ts",
    "lib/audio/soundPrefsEdit.ts",
    "lib/systemApi.ts",
    "lib/voiceSession.ts",
    "lib/displayPrefsEdit.ts",
    "lib/messageRequests.ts",
    "lib/lateActions.ts",
    "components/UserPanel.svelte",
  ]) {
    assert.ok(existsSync(at(path)), path);
    assert.ok(!reached.has(at(path)), `${path} est importé au démarrage par ${chain(reached, at(path))}`);
  }
});

test("everything that captures, cuts or sends a clip stays on demand, only the state it publishes starts with the application", () => {
  const modules = readdirSync(at("lib/clips"), { encoding: "utf8" }).map((name) => `lib/clips/${name}`);
  assert.ok(modules.length >= 12, modules.join(" "));
  const screens = ["ClipTrimmerModal", "ClipTimeline", "ClipShare", "ClipList", "ClipPanel"].map((name) => `components/${name}.svelte`);
  for (const path of [...modules, ...screens, "lib/voiceAddons.ts", "lib/voiceReplay.ts", "lib/webrtc.ts"]) {
    assert.ok(existsSync(at(path)), path);
    assert.ok(!reached.has(at(path)), `${path} est importé au démarrage par ${chain(reached, at(path))}`);
  }
  assert.deepEqual([...reached.keys()].filter((path) => staticImports(path).includes(at("lib/clipState.ts"))), [at("App.svelte")]);
});

test("what must work offline stays in the startup chunk", () => {
  for (const path of [
    "components/PendingMessages.svelte",
    "components/ConnectionBanner.svelte",
    "components/TypingBar.svelte",
    "components/MessageInput.svelte",
    "components/Composer.svelte",
    "lib/outbox.ts",
  ]) {
    assert.ok(reached.has(at(path)), `${path} doit rester au démarrage`);
  }
});

test("what protects a person at startup stays in the startup chunk", () => {
  for (const path of ["lib/cssBoot.ts", "lib/sudoGate.ts", "lib/startIcons.ts", "components/StartIcon.svelte"]) {
    assert.ok(reached.has(at(path)), `${path} doit rester au démarrage`);
  }
});

test("the login, sudo, safe mode, revocation and notice layers never wait for the on-demand icons", () => {
  for (const path of [
    "components/LoginScreen.svelte",
    "components/AuthAlternatives.svelte",
    "components/AccountLinkDialog.svelte",
    "components/SudoPrompt.svelte",
    "components/mods/SafeModeBanner.svelte",
    "components/GlobalLayers.svelte",
    "components/ToastStack.svelte",
    "lib/safeMode.ts",
    "lib/themeStudio.ts",
    "lib/mods/guardWatch.ts",
    "lib/mods/marketGuard.ts",
    "lib/mods/marketRegistry.ts",
    "lib/plugins/pluginStore.ts",
  ]) {
    const needed = modulesFrom(at(path));
    assert.ok(needed.size > 1, path);
    assert.ok(!needed.has(at("lib/icons.ts")), `${path} attend les icônes à la demande par ${chain(needed, at("lib/icons.ts"))}`);
  }
});

test("what opens together with a channel brings neither the on-demand icons nor the shortcut labels, so no extra file is awaited", () => {
  for (const path of ["components/RcordSelect.svelte", "components/OnboardingTour.svelte", "components/Shortcuts.svelte", "lib/activities.ts"]) {
    const needed = modulesFrom(at(path));
    for (const late of ["lib/icons.ts", "lib/keyCombos.ts"]) {
      assert.ok(!needed.has(at(late)), `${path} attend ${late} par ${chain(needed, at(late))}`);
    }
  }
});

type Leaf = { type: string; value?: unknown; consequent?: Leaf; alternate?: Leaf; expression?: Leaf; callee?: { name?: string }; data?: string };
type Attribute = { type: string; name?: string; value?: true | Leaf | Leaf[] };
type Drawn = { name: string; attributes: Attribute[] };

function componentsIn(node: unknown, wanted: string): Drawn[] {
  if (node === null || typeof node !== "object") {
    return [];
  }
  const own = (node as { type?: string }).type === "Component" && (node as Drawn).name === wanted ? [node as Drawn] : [];
  return [...own, ...Object.values(node).flatMap((child: unknown) => componentsIn(child, wanted))];
}

function namesOf(leaf: Leaf): string[] {
  if (leaf.type === "ConditionalExpression") {
    return [...namesOf(leaf.consequent!), ...namesOf(leaf.alternate!)];
  }
  if (leaf.type === "ExpressionTag") {
    return namesOf(leaf.expression!);
  }
  if (leaf.type === "Text") {
    return [leaf.data!];
  }
  return leaf.type === "Literal" ? [String(leaf.value)] : [`calcul : ${leaf.callee?.name ?? leaf.type}`];
}

test("every icon that a startup screen asks for is in the startup list, so none of them can fail to draw", () => {
  const screens = readdirSync(resolve(SRC), { recursive: true, encoding: "utf8" })
    .filter((path) => path.endsWith(".svelte") && !path.endsWith("StartIcon.svelte") && resolve(SRC, path) !== at("components/Icon.svelte"))
    .filter((path) => staticImports(resolve(SRC, path)).includes(at("components/StartIcon.svelte")));
  assert.ok(screens.includes("App.svelte") && screens.length > 20, screens.join(" "));
  for (const screen of screens) {
    const text = readFileSync(resolve(SRC, screen), "utf8");
    const local = /import (\w+) from "[^"]*\/StartIcon\.svelte"/.exec(text)?.[1] ?? "";
    const drawn = componentsIn(parse(text, { modern: true }).fragment, local);
    assert.ok(drawn.length > 0, `${screen} importe StartIcon sans s'en servir`);
    for (const icon of drawn) {
      const value = icon.attributes.find((attribute) => attribute.name === "name")?.value;
      assert.ok(value !== undefined && value !== true, `${screen} : icône sans nom`);
      for (const name of [value].flat().flatMap(namesOf)) {
        assert.ok(Object.hasOwn(START_ICONS, name) || name === "calcul : channelGlyph", `${screen} demande « ${name} », absente de lib/startIcons.ts`);
      }
    }
  }
  for (const kind of ["text", "voice", "category", "forum", "stage", "media", "inconnu"]) {
    for (const shape of [{ kind }, { kind, stage: true }, { kind, is_announcement: true }, { kind, is_temp_voice_generator: true }]) {
      assert.ok(Object.hasOwn(START_ICONS, channelGlyph(shape)), JSON.stringify(shape));
    }
  }
});

test("moved screens are warmed up after sign-in so they open offline", () => {
  const app = readFileSync(at("App.svelte"), "utf8");
  const warm = app.slice(app.indexOf("const pending: Promise<unknown>[] = ["), app.indexOf("WARM_DELAY_MS);"));
  assert.match(warm, /loadModals\(\)/);
  assert.match(warm, /loadShortcuts\(\)/);
  assert.match(app, /const loadModals = \(\) => import\("\.\/components\/AppModals\.svelte"\);/);
  assert.match(app, /const loadShortcuts = \(\) => import\("\.\/components\/Shortcuts\.svelte"\);/);
});
