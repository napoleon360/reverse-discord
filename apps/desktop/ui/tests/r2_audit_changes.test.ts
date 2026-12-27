import assert from "node:assert/strict";
import { test } from "node:test";
import { sharedModule } from "./support/render.ts";

const { describeChanges } = await sharedModule<typeof import("../src/lib/auditChanges.ts")>("lib/auditChanges");

test("the audit log says in words that a channel is no longer encrypted, and only what changed", () => {
  const before = { id: "30", name: "Atelier", voice_encrypted: true, user_limit: null, permission_overwrites: [] };
  assert.deepEqual(describeChanges({ old: before, new: { ...before, voice_encrypted: false } }), [
    "Chiffrement des appels : chiffré (expérimental) → non chiffré",
  ]);
  assert.deepEqual(describeChanges({ old: before, new: { ...before, name: "Bureau", user_limit: 5 } }), [
    "Nom : Atelier → Bureau",
    "Limite de places : aucun → 5",
  ]);
  assert.deepEqual(describeChanges({ old: before, new: before }), []);
});

test("the other entries keep every value they hold", () => {
  assert.deepEqual(describeChanges({ nick: { old: null, new: "Bob" }, server_mute: true }), ["nick : aucun → Bob", "server_mute : oui"]);
  assert.deepEqual(describeChanges({ old: null, new: { name: "Atelier" } }), ["Avant : aucun", 'Après : {"name":"Atelier"}']);
  for (const nothing of [null, undefined, "x", [1]]) {
    assert.deepEqual(describeChanges(nothing), []);
  }
});
