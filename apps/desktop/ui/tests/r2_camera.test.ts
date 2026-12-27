import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";
import { captures, enter, openVoiceRig, published, requests, turns } from "./support/voiceRig.ts";

const HERE = "20";
const { store, session, shared } = await openVoiceRig();
const { app } = store;
const { EFFECT_REFUSED, cameraRefusal } = await import("../src/lib/cameraStatus.ts");
const { toasts } = await import("../src/lib/panels.ts");

const choose = (cameraEffect: "none" | "blur" | "office"): void => app.update((state) => ({ ...state, audio: { ...state.audio, cameraEffect } }));

const shownStates = (): unknown[] => requests.filter(({ path }) => path.endsWith("/voice/state")).map(({ body }) => body?.self_video);

async function clear(): Promise<void> {
  await session.endCamera(false);
  shared.disconnectVoice();
  await turns();
  captures.length = 0;
  published.length = 0;
  requests.length = 0;
  await enter(store, HERE);
}

for (const effect of ["blur", "office"] as const) {
  test(`une caméra dont l'arrière-plan « ${effect} » ne peut pas s'appliquer n'envoie aucune image et le dit`, async () => {
    await clear();
    choose(effect);
    assert.equal(await session.startCamera(), false);
    await turns();
    assert.deepEqual(published, []);
    assert.equal(captures.length, 1);
    assert.equal(captures.some((capture) => capture.live()), false);
    assert.equal(shownStates().includes(true), false);
    assert.equal(get(app).cameraOn, false);
    assert.equal(get(cameraRefusal), EFFECT_REFUSED);
    const [toast] = get(toasts);
    assert.deepEqual([toast.action?.label, toast.other?.label], ["Réessayer", "Activer sans arrière-plan"]);
    toast.action?.run();
    await turns();
    assert.deepEqual(published, []);
    assert.equal(get(toasts).length, 1);
    get(toasts)[0].other?.run();
    await turns();
    assert.deepEqual(published, [{ place: HERE, source: "camera", live: true }]);
    assert.equal(get(app).cameraOn, true);
    assert.equal(get(app).audio.cameraEffect, effect);
    assert.deepEqual([get(cameraRefusal), get(toasts).length], [null, 0]);
  });
}

test("un arrière-plan choisi pendant que la caméra tourne la coupe avant toute autre image s'il ne peut pas s'appliquer", async () => {
  await clear();
  choose("none");
  assert.equal(await session.startCamera(), true);
  published.length = 0;
  choose("blur");
  assert.equal(await session.restartCamera(), false);
  await turns();
  assert.deepEqual(published, [{ place: HERE, source: "camera", live: false }]);
  assert.equal(captures.some((capture) => capture.live()), false);
  assert.equal(shownStates().at(-1), false);
  assert.equal(get(app).cameraOn, false);
  assert.equal(get(toasts).length, 1);
  session.forgetSeal();
  assert.deepEqual([get(cameraRefusal), get(toasts).length], [null, 0], "the offer to show the room ends with the call");
  choose("none");
  assert.equal(await session.restartCamera(), true);
  assert.equal(get(app).cameraOn, false);
  await clear();
});
