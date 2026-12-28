import assert from "node:assert/strict";
import { test } from "node:test";
import { channelShown } from "../src/lib/channelFilter.ts";
import { readHideMuted, withHideMuted } from "../src/lib/hideMuted.ts";
import { foldText, searchSettings } from "../src/lib/settingsCatalog.ts";
import type { SettingsEntry } from "../src/lib/settingsCatalog.ts";

const ENTRIES: readonly SettingsEntry[] = [
  { id: "account", label: "Compte", options: [{ label: "Avatar", anchor: "avatar" }, { label: "Mot de passe" }] },
  {
    id: "voice",
    label: "Voix & Vidéo",
    options: [
      { label: "Micro", anchor: "voice" },
      { label: "Volume du micro", anchor: "voice" },
      { label: "Annulation d'écho", anchor: "voice" },
      { label: "Caméra et aperçu vidéo", anchor: "camera" },
    ],
  },
  { id: "appearance", label: "Apparence", options: [{ label: "Thème", anchor: "theme" }] },
];

test("the settings search ignores case and accents and matches every word", () => {
  assert.equal(foldText("  Écho Vidéo "), "echo video");
  assert.deepEqual(
    searchSettings(ENTRIES, "").map((hit) => hit.id),
    ["account", "voice", "appearance"],
  );
  assert.ok(searchSettings(ENTRIES, "   ").every((hit) => hit.options.length === 0));
  const micro = searchSettings(ENTRIES, "MICRO");
  assert.deepEqual(micro.map((hit) => hit.id), ["voice"]);
  assert.deepEqual(micro[0].options.map((option) => option.label), ["Micro", "Volume du micro"]);
  const echo = searchSettings(ENTRIES, "echo");
  assert.deepEqual(echo.map((hit) => hit.id), ["voice"]);
  assert.deepEqual(echo[0].options, [{ label: "Annulation d'écho", anchor: "voice" }]);
  const section = searchSettings(ENTRIES, "appar");
  assert.deepEqual(section, [{ id: "appearance", label: "Apparence", options: [] }]);
  const crossed = searchSettings(ENTRIES, "voix camera");
  assert.deepEqual(crossed.map((hit) => hit.id), ["voice"]);
  assert.deepEqual(crossed[0].options.map((option) => option.anchor), ["camera"]);
  assert.deepEqual(searchSettings(ENTRIES, "zzz"), []);
});

test("the hidden muted channels are remembered per guild", () => {
  assert.deepEqual(readHideMuted(null), []);
  assert.deepEqual(readHideMuted("{}"), []);
  assert.deepEqual(readHideMuted("nope"), []);
  assert.deepEqual(readHideMuted(JSON.stringify(["12", 7, "abc", "12", "34"])), ["12", "34"]);
  const once = withHideMuted([], "12", true);
  assert.deepEqual(once, ["12"]);
  assert.deepEqual(withHideMuted(once, "12", true), ["12"]);
  assert.deepEqual(withHideMuted(withHideMuted(once, "34", true), "12", false), ["34"]);
  assert.deepEqual(withHideMuted(once, "not-an-id", true), ["12"]);
  assert.deepEqual(readHideMuted(JSON.stringify(withHideMuted(once, "34", true))), ["12", "34"]);
});

test("a muted text channel is hidden unless it holds a mention or is open", () => {
  const muted = { kind: "text", muted: true, mentions: 0, active: false, hideMuted: true };
  assert.equal(channelShown(muted), false);
  assert.equal(channelShown({ ...muted, hideMuted: false }), true);
  assert.equal(channelShown({ ...muted, mentions: 2 }), true);
  assert.equal(channelShown({ ...muted, active: true }), true);
  assert.equal(channelShown({ ...muted, muted: false }), true);
  assert.equal(channelShown({ ...muted, kind: "voice" }), true);
  assert.equal(channelShown({ ...muted, kind: "category" }), true);
});
