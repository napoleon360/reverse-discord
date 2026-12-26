import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { get } from "svelte/store";

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith(".") && !/\.[a-z]+$/.test(specifier) && context.parentURL?.includes("/src/lib/")) {
      return nextResolve(`${specifier}.ts`, context);
    }
    return nextResolve(specifier, context);
  },
});

const { ApiError, UnreachableError } = await import("../src/lib/api.ts");
const { RETURN_HOLD_MS, RIGHTS_UNREADABLE, VOICE_RETURN_MS, returnsLater, voiceReturnDelay } = await import(
  "../src/lib/voiceReturn.ts"
);
const { holdDecision } = await import("../src/lib/streamHold.ts");
const { showVoiceNotice, voiceNoticeText } = await import("../src/lib/voiceNotices.ts");
const { toasts } = await import("../src/lib/panels.ts");
const { dismissToast } = await import("../src/lib/toasts.ts");

test("un droit illisible ou un serveur injoignable garde la place, un refus la termine", () => {
  assert.equal(returnsLater(new ApiError(503, RIGHTS_UNREADABLE, "unreadable")), true);
  assert.equal(returnsLater(new ApiError(500, null, "erreur")), true);
  assert.equal(returnsLater(new ApiError(429, null, "trop")), true);
  assert.equal(returnsLater(new UnreachableError(new TypeError("fetch"))), true);
  assert.equal(returnsLater(new ApiError(403, null, "refus")), false);
  assert.equal(returnsLater(new ApiError(404, null, "salon supprimé")), false);
  assert.equal(returnsLater(new Error("autre")), false);
});

test("les nouveaux essais sont étalés entre vingt et trente secondes", () => {
  assert.equal(voiceReturnDelay(0), VOICE_RETURN_MS);
  assert.equal(voiceReturnDelay(1), 30_000);
  assert.ok(voiceReturnDelay(0.5) > VOICE_RETURN_MS && voiceReturnDelay(0.5) < 30_000);
});

test("la sortie pour droit perdu dit ce qui est perdu, sans nommer de salon ni de rôle", () => {
  const ended = voiceNoticeText("ended", ["connect"], "");
  assert.match(ended.body, /Vous n'avez plus le droit d'être dans ce vocal/);
  assert.match(ended.body, /partage/);
  assert.doesNotMatch(voiceNoticeText("ended", [], "").body, /n'avez plus le droit/);
  const reduced = voiceNoticeText("reduced", ["stream", "priority", "stage", "speak", "inconnu"], "").body;
  for (const expected of [/partager votre écran/, /voix prioritaire/, /intervenant/, /ne pouvez plus parler/]) {
    assert.match(reduced, expected);
  }
  assert.doesNotMatch(reduced, /undefined|inconnu/);
  assert.match(voiceNoticeText("back", [], "").title, /De retour dans le vocal/);
  assert.equal(voiceNoticeText("refused", [], "Salon complet").body, "Salon complet");
});

test("un avis vide ne s'affiche pas et une perte porte le ton d'alerte", () => {
  showVoiceNotice("reduced", ["inconnu"], "");
  assert.equal(get(toasts).length, 0);
  showVoiceNotice("ended", ["connect"], "");
  showVoiceNotice("back", [], "");
  assert.deepEqual(
    get(toasts).map((toast) => toast.tone),
    ["warning", "info"],
  );
  for (const toast of get(toasts)) {
    dismissToast(toast.id);
  }
});

const store = ["store", "voiceSession"].map((name) => readFileSync(new URL(`../src/lib/${name}.ts`, import.meta.url), "utf8")).join("\n");

function body(name: string): string {
  const start = store.indexOf(`function ${name}(`);
  assert.ok(start > 0, name);
  return store.slice(start, store.indexOf("\n}\n", start));
}

test("un vocal rouvert tout seul pendant une panne attend le retour au lieu d'abandonner", () => {
  for (const name of ["followSeat", "applyVoiceMode", "recoverVoice"]) {
    assert.match(body(name), /reenterVoice\(/, name);
    assert.doesNotMatch(body(name), /\benterVoice\(/, name);
  }
  for (const name of ["applyVoiceState", "seatChanged"]) {
    assert.match(body(name), /followSeat\(/, name);
    assert.doesNotMatch(body(name), /\benterVoice\(/, name);
  }
  assert.match(body("reenterVoice"), /returnsLater\(failure\)[\s\S]*suspendVoice\(\)/);
});

test("un partage regardé attend le retour de son auteur, quel que soit l'ordre des départs et des retours", () => {
  const live = { present: true, sameChannel: true, broadcasting: true };
  const gone = { present: false, sameChannel: false, broadcasting: false };
  assert.ok(RETURN_HOLD_MS > voiceReturnDelay(1));
  assert.equal(holdDecision(gone, 0, voiceReturnDelay(1), RETURN_HOLD_MS), "hold");
  assert.equal(holdDecision(live, 0, voiceReturnDelay(1), RETURN_HOLD_MS), "resume");
  assert.equal(holdDecision(gone, 0, RETURN_HOLD_MS, RETURN_HOLD_MS), "drop");
  assert.match(body("suspendVoice"), /releaseHolds\(\);[\s\S]*held: false, stream: null/);
  assert.match(body("pruneWatching"), /suspended === true \|\| comingBack\) \{\s+return;/);
  assert.match(body("restoreVideo"), /comingBack\) \{[\s\S]*held: true, stream: null[\s\S]*holdStream\(entry, RETURN_HOLD_MS\)/);
});
