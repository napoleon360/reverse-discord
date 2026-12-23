import assert from "node:assert/strict";
import { test } from "node:test";
import {
  PICKER_FPS,
  PICKER_RESOLUTIONS,
  fpsLabel,
  initialTab,
  keptSelection,
  nativeRequest,
  pickerCards,
  readSources,
  sameSource,
  sourceExists,
} from "../src/lib/screenPicker.ts";
import { assembleShareProfile, pickerDefaults } from "../src/lib/shareProfile.ts";
import type { CaptureSources } from "../src/lib/screenPicker.ts";
import { MEMBER_LIST_KEY, readMemberListHidden, storeMemberListHidden } from "../src/lib/layoutPrefs.ts";
import { sharedModule } from "./support/render.ts";

const { ROLE_COLOR_DEFAULT, ROLE_SWATCHES, pickedRoleColor, roleColorHex } = await sharedModule<typeof import("../src/lib/roleColors.ts")>("lib/roleColors");

const SOURCES: CaptureSources = {
  screens: [
    { id: "\\\\.\\DISPLAY2", name: "Écran 2 (1920×1080)", width: 1920, height: 1080, primary: false, thumbnail_data_url: null },
    { id: "\\\\.\\DISPLAY1", name: "Écran 1 (2560×1440)", width: 2560, height: 1440, primary: true, thumbnail_data_url: "data:image/jpeg;base64,AAAA" },
  ],
  windows: [
    { id: "131242", title: "Notes — Bloc-notes", app_name: "notepad.exe", width: 1024, height: 768, minimized: false, thumbnail_data_url: "data:image/jpeg;base64,BBBB" },
    { id: "65812", title: "Partie en cours", app_name: "", width: 1600, height: 900, minimized: true, thumbnail_data_url: null },
  ],
};

test("every resolution and frame rate assembles into a share profile the SFU knows", () => {
  const expected: Record<string, string> = {
    "720p/30": "720p30",
    "720p/60": "720p60",
    "1080p/30": "1080p30",
    "1080p/60": "1080p60",
    "1440p/30": "1440p30",
    "1440p/60": "1440p60",
    "2160p/30": "2160p30",
    "2160p/60": "2160p60",
  };
  for (const resolution of PICKER_RESOLUTIONS) {
    for (const fps of PICKER_FPS) {
      const choice = assembleShareProfile(resolution, fps, true);
      assert.equal(choice.profile, expected[`${resolution}/${fps}`]);
      assert.equal(choice.fps, fps);
      assert.equal(choice.resolution, resolution);
      assert.equal(choice.audio, true);
    }
  }
  assert.deepEqual(
    { width: assembleShareProfile("720p", 30, false).width, height: assembleShareProfile("720p", 30, false).height },
    { width: 1280, height: 720 },
  );
  assert.equal(assembleShareProfile("1080p", 60, false).width, 1920);
  assert.equal(assembleShareProfile("1440p", 30, false).height, 1440);
  assert.equal(assembleShareProfile("1440p", 30, false).audio, false);
  assert.equal(fpsLabel(60), "60 FPS");
});

test("the picker starts from the saved profile", () => {
  assert.deepEqual(pickerDefaults("720p30"), { resolution: "720p", fps: 30 });
  assert.deepEqual(pickerDefaults("1080p60"), { resolution: "1080p", fps: 60 });
  assert.deepEqual(pickerDefaults("1440p60"), { resolution: "1440p", fps: 60 });
});

test("a choice becomes the arguments of start_native_capture", () => {
  const choice = assembleShareProfile("1440p", 30, true);
  assert.deepEqual(nativeRequest(choice, { kind: "window", id: "131242" }), {
    sourceKind: "window",
    sourceId: "131242",
    width: 2560,
    height: 1440,
    fps: 30,
    captureAudio: true,
    legacyCapture: false,
  });
  assert.equal(nativeRequest(choice, { kind: "screen", id: "DISPLAY1" }, true).legacyCapture, true);
});

test("cards describe applications and screens", () => {
  const applications = pickerCards(SOURCES, "applications");
  assert.deepEqual(
    applications.map((card) => [card.kind, card.id, card.title, card.detail, card.thumbnail]),
    [
      ["window", "131242", "Notes — Bloc-notes", "notepad.exe · 1024×768", "data:image/jpeg;base64,BBBB"],
      ["window", "65812", "Partie en cours", "Application · réduite", null],
    ],
  );
  const screens = pickerCards(SOURCES, "screens");
  assert.deepEqual(
    screens.map((card) => [card.title, card.detail]),
    [
      ["Écran 2 (1920×1080)", "1920×1080"],
      ["Écran 1 (2560×1440)", "Écran principal"],
    ],
  );
});

test("the selection survives a refresh only while its source exists", () => {
  assert.equal(initialTab(SOURCES), "applications");
  assert.equal(initialTab({ screens: SOURCES.screens, windows: [] }), "screens");
  assert.equal(keptSelection(SOURCES, "applications", null), null);
  assert.deepEqual(keptSelection(SOURCES, "screens", null), { kind: "screen", id: "\\\\.\\DISPLAY1" });
  const window = { kind: "window" as const, id: "131242" };
  assert.deepEqual(keptSelection(SOURCES, "applications", window), window);
  assert.equal(sourceExists(SOURCES, { kind: "window", id: "1" }), false);
  assert.equal(keptSelection(SOURCES, "applications", { kind: "window", id: "1" }), null);
  assert.equal(sameSource(window, { kind: "window", id: "131242" }), true);
  assert.equal(sameSource(window, { kind: "screen", id: "131242" }), false);
  assert.equal(sameSource(null, window), false);
});

test("source lists from the bridge are read defensively", () => {
  const read = readSources({
    screens: [{ id: "a", name: "Écran 1 (1×1)", width: 1, height: 1, primary: true, thumbnail_data_url: "javascript:alert(1)" }, { name: "sans id" }, 4],
    windows: "invalide",
  });
  assert.deepEqual(read, {
    screens: [{ id: "a", name: "Écran 1 (1×1)", width: 1, height: 1, primary: true, thumbnail_data_url: null }],
    windows: [],
  });
  assert.deepEqual(readSources(null), { screens: [], windows: [] });
});

test("the member list visibility is remembered in localStorage", () => {
  const store = new Map<string, string>();
  const storage = {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => void store.set(key, value),
  };
  assert.equal(readMemberListHidden(storage), false);
  storeMemberListHidden(storage, true);
  assert.equal(store.get(MEMBER_LIST_KEY), "hidden");
  assert.equal(readMemberListHidden(storage), true);
  storeMemberListHidden(storage, false);
  assert.equal(readMemberListHidden(storage), false);
  assert.equal(readMemberListHidden(null), false);
  const broken = {
    getItem: () => {
      throw new Error("refusé");
    },
  };
  assert.equal(readMemberListHidden(broken), false);
});

test("role colours keep black, reject garbage and show the default grey only for no colour", () => {
  assert.equal(pickedRoleColor("#22cc55"), 0x22cc55);
  assert.equal(pickedRoleColor("#000000"), 1);
  assert.equal(pickedRoleColor("rouge"), 0);
  assert.equal(pickedRoleColor(""), 0);
  assert.equal(roleColorHex(0), ROLE_COLOR_DEFAULT);
  assert.equal(roleColorHex(0xff0000), "#ff0000");
  assert.equal(roleColorHex(1), "#000001");
  assert.equal(ROLE_SWATCHES.length, 20);
  assert.ok(ROLE_SWATCHES.every((color) => color > 0 && color <= 0xffffff));
});
