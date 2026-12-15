import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { dropTarget } from "../src/lib/games/lobbyKit.ts";
import { DEEP_JOINED, DEEP_OFFLINE, DEEP_REFUSALS, cutNotice, deepFailed, deepOffered, deepRefusal, deepRunning } from "../src/lib/games/deepReview.ts";
import type { Progress, Report } from "../src/lib/games/chessReviewView.ts";
import { tabTarget } from "../src/lib/tabKeys.ts";

const read = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

function report(overrides: Partial<Report> = {}): Report {
  return {
    engine: "Stockfish 17",
    depth: 14,
    startFen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    result: "1-0",
    termination: "checkmate",
    totalPlies: 7,
    analyzedPlies: 7,
    truncated: false,
    opening: null,
    white: { name: "alice", accuracy: null, acpl: null, counts: {} } as unknown as Report["white"],
    black: { name: "bob", accuracy: null, acpl: null, counts: {} } as unknown as Report["black"],
    keyMoments: [],
    plies: Array.from({ length: 7 }, () => ({}) as Report["plies"][number]),
    ...overrides,
  };
}

function progress(overrides: Partial<Progress> = {}): Progress {
  return { resultId: "1", status: "ready", profile: "quick", depth: 14, analyzedPlies: 7, totalPlies: 7, error: null, ...overrides };
}

test("a stale summary removes the missed topics banner without a reload", () => {
  const banner = read("../src/components/MissedTopics.svelte");
  assert.match(banner, /onDispatch\(/);
  assert.match(banner, /CHANNEL_SUMMARIES_UPDATE/);
  assert.match(banner, /onDestroy\(stop\)/);
  const drawer = read("../src/components/TopicsPanel.svelte");
  assert.match(drawer, /CHANNEL_SUMMARIES_UPDATE/);
});

test("the inactive groups cleanup counts every group from the server", () => {
  const modal = read("../src/components/InactiveGroupsModal.svelte");
  assert.match(modal, /groupCount = listed\.group_count/);
  assert.match(modal, /remainingGroups\(groupCount, selected\.length\)/);
  assert.doesNotMatch(modal, /\$app\.dms\.filter\(\(entry\) => entry\.is_group/);
  assert.match(read("../src/lib/summaries.ts"), /group_count: number/);
});

test("reaction tabs move with the arrows, Home and End and keep a single tab stop", () => {
  assert.equal(tabTarget(3, 0, "ArrowRight"), 1);
  assert.equal(tabTarget(3, 2, "ArrowRight"), 0);
  assert.equal(tabTarget(3, 0, "ArrowLeft"), 2);
  assert.equal(tabTarget(3, 1, "ArrowDown"), 2);
  assert.equal(tabTarget(3, 1, "ArrowUp"), 0);
  assert.equal(tabTarget(3, 1, "Home"), 0);
  assert.equal(tabTarget(3, 1, "End"), 2);
  assert.equal(tabTarget(3, 1, "Enter"), null);
  assert.equal(tabTarget(3, 1, "a"), null);
  assert.equal(tabTarget(0, 0, "ArrowRight"), null);
  const modal = read("../src/components/ReactionDetailsModal.svelte");
  assert.match(modal, /tabindex=\{current\?\.emoji === entry\.emoji \? 0 : -1\}/);
  assert.match(modal, /tabindex=\{superKind \? -1 : 0\}/);
  assert.match(modal, /tabindex=\{superKind \? 0 : -1\}/);
  assert.equal((modal.match(/onkeydown=\{\(event\) => void moveTab\(/g) ?? []).length, 3);
  assert.match(modal, /role="tabpanel"/);
  assert.equal((modal.match(/aria-controls="reaction-panel"/g) ?? []).length, 3);
  assert.equal((modal.match(/id="reaction-panel"/g) ?? []).length, 2);
  const empty = modal.slice(modal.indexOf("{#if shown.length === 0}"), modal.indexOf('data-testid="reaction-kind-empty"'));
  assert.match(empty, /id="reaction-panel"/);
  assert.match(empty, /role="tabpanel"/);
  assert.match(empty, /aria-labelledby=\{superKind \? "reaction-kind-super" : "reaction-kind-normal"\}/);
  assert.match(modal, /\.layout > \.ui-empty \{\s*grid-column: 1 \/ -1;/);
});

test("a full preset shelf still lets you replace a preset by its name", () => {
  const presets = read("../src/components/activities/lobby/LobbyPresets.svelte");
  assert.doesNotMatch(presets, /disabled=\{\(shelf\?\.saved\.length \?\? 0\) >= PERSONAL_MAX\}/);
  assert.match(presets, /<datalist id=\{`\$\{uid\}-names`\}>/);
  assert.match(presets, /reprenez le nom d'un préréglage existant pour le remplacer/);
});

test("a finger drop lands on the category under it, or the nearest one", () => {
  const boxes = [
    { left: 0, top: 0, right: 100, bottom: 40 },
    { left: 110, top: 0, right: 210, bottom: 40 },
    null,
    { left: 0, top: 50, right: 100, bottom: 90 },
  ];
  assert.equal(dropTarget(boxes, 50, 20), 0);
  assert.equal(dropTarget(boxes, 150, 10), 1);
  assert.equal(dropTarget(boxes, 60, 70), 3);
  assert.equal(dropTarget(boxes, 105, 20), 0);
  assert.equal(dropTarget(boxes, 400, 80), 1);
  assert.equal(dropTarget([], 10, 10), null);
  const lobby = read("../src/components/activities/PetitBacLobby.svelte");
  assert.match(lobby, /onpointerdown=\{\(event\) => onGripDown\(event, index\)\}/);
  assert.match(lobby, /event\.pointerType === "mouse"/);
  assert.match(lobby, /setPointerCapture/);
  assert.match(lobby, /touch-action: none/);
});

test("a review cut under its size cap says so on screen", () => {
  assert.equal(cutNotice(report()), null);
  const cut = report({ totalPlies: 3700, analyzedPlies: 300, truncated: true, plies: Array.from({ length: 2900 }, () => ({}) as Report["plies"][number]) });
  assert.equal(cutNotice(cut), "Partie très longue : le bilan affiche les 2900 premiers demi-coups sur 3700, le reste n'a pas pu être gardé.");
  assert.match(read("../src/components/activities/review/ChessReview.svelte"), /data-testid="review-cut"/);
});

test("curve markers are buttons reached one by one with the arrows", () => {
  const curve = read("../src/components/activities/review/EvalCurve.svelte");
  assert.match(curve, /role="toolbar"/);
  assert.match(curve, /<button\s+type="button"\s+class="marker"/);
  assert.match(curve, /tabindex=\{position === tabStop \? 0 : -1\}/);
  assert.match(curve, /aria-label=\{markerName\(marker\.index\)\}/);
  assert.match(curve, /onkeydown=\{\(event\) => void onMarkerKey\(event, position\)\}/);
  assert.doesNotMatch(curve, /class="marker"[^>]*aria-hidden="true"/s);
  const slider = curve.slice(curve.indexOf('role="slider"'), curve.indexOf("{#if markers.length > 0}"));
  assert.doesNotMatch(slider, /<button/);
});

test("the deep review is offered, followed and refused in French", () => {
  assert.equal(deepOffered(report(), progress()), true);
  assert.equal(deepOffered(report({ engine: null, analyzedPlies: 0 }), progress({ status: "engine_unavailable" })), false);
  assert.equal(deepOffered(report(), progress({ profile: "deep", status: "running" })), false);
  assert.equal(deepOffered(report(), progress({ profile: "deep", status: "ready", depth: 20 })), false);
  assert.equal(deepOffered(report(), progress({ profile: "deep", status: "failed" })), true);
  assert.equal(deepRunning(progress({ profile: "deep", status: "queued" })), true);
  assert.equal(deepRunning(progress({ profile: "quick", status: "running" })), false);
  assert.equal(deepFailed(progress({ profile: "deep", status: "failed" })), true);
  for (const code of [40144, 40145, 40146, 40147]) {
    const text = deepRefusal({ code, status: 400 });
    assert.equal(text, DEEP_REFUSALS[code]);
    assert.match(text ?? "", /approfondie/);
  }
  assert.match(DEEP_REFUSALS[40147] ?? "", /Stockfish n'est pas installé/);
  assert.match(DEEP_REFUSALS[40146] ?? "", /4 bilans/);
  assert.match(DEEP_REFUSALS[40145] ?? "", /File d'analyse pleine/);
  assert.match(DEEP_REFUSALS[40144] ?? "", /trop longue/);
  assert.equal(deepRefusal({ offline: true }), DEEP_OFFLINE);
  assert.match(deepRefusal({ status: 429 }) ?? "", /Trop de bilans/);
  assert.match(deepRefusal({ status: 503 }) ?? "", /redémarre/);
  assert.equal(deepRefusal({ status: 500 }), null);
  assert.match(DEEP_JOINED, /bilan rapide/);
  const review = read("../src/components/activities/review/ChessReview.svelte");
  assert.match(review, /launchReview\(id, "deep"\)/);
  for (const testid of ["review-deep", "review-deep-progress", "review-deep-failed", "review-deep-note"]) {
    assert.match(review, new RegExp(`data-testid="${testid}"`));
  }
});

const IDREF = /\s(aria-controls|aria-labelledby|aria-describedby|aria-activedescendant|aria-owns|aria-errormessage|describedby|list|for)=(\{(?:[^{}]|\{[^{}]*\})*\}|"[^"]*")/g;
const DECLARED = /\sid=(\{(?:[^{}]|\{[^{}]*\})*\}|"[^"]*")/g;

function idTokens(value: string): string[] {
  if (value.startsWith('"')) {
    return [value.slice(1, -1)];
  }
  const inner = value.slice(1, -1);
  const literals = [...inner.matchAll(/"([^"]+)"|`([^`]+)`/g)].map((found) => (found[1] ?? found[2] ?? "").replace(/\$\{[^}]*\}/g, "${}"));
  return literals.length > 0 ? literals : [inner.trim()];
}

function dangling(path: string): string[] {
  const source = read(path).replace(/<script[\s\S]*?<\/script>/, "").replace(/<style[\s\S]*?<\/style>/, "");
  const declared = new Set([...source.matchAll(DECLARED)].flatMap((found) => idTokens(found[1] ?? "")));
  return [...source.matchAll(IDREF)].flatMap((found) => idTokens(found[2] ?? "").map((token) => `${found[1]}=${token}`)).filter((entry) => !declared.has(entry.slice(entry.indexOf("=") + 1)));
}

function guarded(source: string, reference: RegExp, target: RegExp, condition: string): void {
  const referenced = source.search(reference);
  const declared = source.search(target);
  assert.ok(referenced >= 0 && declared >= 0, `${reference} and ${target} are both present`);
  const opening = source.lastIndexOf(`{#if ${condition}}`, declared);
  assert.ok(opening >= 0 && source.indexOf("{/if}", opening) > declared, `${target} renders under {#if ${condition}}`);
}

test("every id named by the reaction tabs belongs to the reaction window", () => {
  assert.deepEqual(dangling("../src/components/ReactionDetailsModal.svelte"), []);
});

test("the curve markers name themselves without pointing at another element", () => {
  const curve = read("../src/components/activities/review/EvalCurve.svelte");
  assert.deepEqual(dangling("../src/components/activities/review/EvalCurve.svelte"), []);
  assert.doesNotMatch(curve.slice(curve.indexOf('role="toolbar"')), /aria-(controls|labelledby|describedby)=/);
});

test("every id named by the review screen and its deep review button belongs to it", () => {
  const review = read("../src/components/activities/review/ChessReview.svelte");
  assert.deepEqual(dangling("../src/components/activities/review/ChessReview.svelte"), []);
  const button = review.slice(review.indexOf('data-testid="review-deep"') - 400, review.indexOf('data-testid="review-deep"'));
  assert.doesNotMatch(button.slice(button.lastIndexOf("<button")), /aria-(controls|labelledby|describedby)=/);
});

test("the preset name field points at its name list and hint only when both are shown", () => {
  const presets = read("../src/components/activities/lobby/LobbyPresets.svelte");
  assert.deepEqual(dangling("../src/components/activities/lobby/LobbyPresets.svelte"), []);
  assert.match(presets, /list=\{full \? `\$\{uid\}-names` : undefined\}/);
  assert.match(presets, /aria-describedby=\{full \? `\$\{uid\}-full` : undefined\}/);
  guarded(presets, /list=\{full/, /<datalist id=\{`\$\{uid\}-names`\}>/, "full");
  guarded(presets, /aria-describedby=\{full/, /id=\{`\$\{uid\}-full`\}/, "full");
});

test("the Petit Bac start button points at its blocker only while it is shown", () => {
  const lobby = read("../src/components/activities/PetitBacLobby.svelte");
  assert.deepEqual(dangling("../src/components/activities/PetitBacLobby.svelte"), []);
  assert.match(lobby, /describedby=\{blocker === null \? undefined : `\$\{uid\}-blocker`\}/);
  guarded(lobby, /describedby=\{blocker/, /id=\{`\$\{uid\}-blocker`\}/, "blocker !== null");
});
