import assert from "node:assert/strict";
import { test } from "node:test";
import {
  NO_WHISPER,
  WHISPER_TARGETS_MAX,
  toggledTarget,
  whisperAfter,
  whisperReaches,
} from "../src/lib/whisper.ts";
import { WHISPER_BACK_LABEL, namesList, whisperHeadline, whisperMenuLabel } from "../src/lib/whisperView.ts";
import { OVERLAY_LIMIT, overlayRoster } from "../src/lib/overlayModel.ts";
import type { OverlayInput, OverlayPresence } from "../src/lib/overlayModel.ts";
import { OVERLAY_TONES, describeRow, initialsOf, readSnapshot, toneOf } from "../src/overlay/view.ts";
import { SOUND_EVENTS, SOUND_LABELS, soundRecipe, soundSignature } from "../src/lib/soundfx.ts";

const ME = "1";
const BOB = "2";
const CAROL = "3";

function presence(channelId: string, patch: Partial<OverlayPresence> = {}): OverlayPresence {
  return { channelId, muted: false, deafened: false, serverMuted: false, serverDeafened: false, ...patch };
}

function roster(patch: Partial<OverlayInput> = {}): OverlayInput {
  return {
    selfId: ME,
    channelId: "10",
    connected: true,
    voiceStates: { [ME]: presence("10"), [BOB]: presence("10"), [CAROL]: presence("10"), "4": presence("11") },
    speaking: {},
    whisperTargets: [],
    whisperFrom: [],
    label: (userId) => ({ name: { [ME]: "Moi", [BOB]: "Bob", [CAROL]: "Carol" }[userId] ?? userId, avatar: null }),
    ...patch,
  };
}

test("whisper updates keep the full target list for the author and a mark for each target", () => {
  const mine = whisperAfter(NO_WHISPER, { user_id: ME, targets: [BOB, CAROL] }, ME);
  assert.deepEqual(mine, { targets: [BOB, CAROL], from: [] });
  assert.deepEqual(whisperAfter(mine, { user_id: ME, targets: [] }, ME), { targets: [], from: [] });

  const told = whisperAfter(NO_WHISPER, { user_id: BOB, targets: [ME] }, ME);
  assert.deepEqual(told.from, [BOB]);
  const again = whisperAfter(told, { user_id: BOB, targets: [ME] }, ME);
  assert.deepEqual(again.from, [BOB]);
  const both = whisperAfter(again, { user_id: CAROL, targets: [ME] }, ME);
  assert.deepEqual(both.from, [BOB, CAROL]);
  assert.deepEqual(whisperAfter(both, { user_id: BOB, targets: [] }, ME).from, [CAROL]);
  assert.deepEqual(whisperAfter(both, { user_id: BOB, targets: ["9"] }, ME).from, [CAROL]);

  assert.equal(whisperAfter(both, { targets: [ME] }, ME), both);
  assert.equal(whisperAfter(both, { user_id: BOB, targets: [ME] }, null), both);
  assert.deepEqual(whisperAfter(NO_WHISPER, { user_id: ME, targets: [BOB, 7, null] }, ME).targets, [BOB]);
});

test("toggling a target is bounded and the peer-to-peer send follows the targets", () => {
  assert.deepEqual(toggledTarget([], BOB), [BOB]);
  assert.deepEqual(toggledTarget([BOB, CAROL], BOB), [CAROL]);
  const crowd = Array.from({ length: WHISPER_TARGETS_MAX }, (_, index) => String(100 + index));
  const pushed = toggledTarget(crowd, BOB);
  assert.equal(pushed.length, WHISPER_TARGETS_MAX);
  assert.equal(pushed[pushed.length - 1], BOB);
  assert.ok(!pushed.includes("100"));

  assert.ok(whisperReaches([], CAROL));
  assert.ok(whisperReaches([BOB], BOB));
  assert.ok(!whisperReaches([BOB], CAROL));
});

test("the banner and the menu name the whispered members", () => {
  assert.equal(whisperHeadline([]), "Chuchotement");
  assert.equal(whisperHeadline(["Bob"]), "Chuchotement vers Bob");
  assert.equal(whisperHeadline(["Bob", "Carol"]), "Chuchotement vers Bob et Carol");
  assert.equal(namesList(["Bob", "Carol", "Dan"]), "Bob, Carol et Dan");
  assert.equal(namesList(["Bob", "Carol", "Dan", "Eve", "Finn"]), "Bob, Carol et 3 autres");
  assert.equal(WHISPER_BACK_LABEL, "Cliquer pour revenir à tous");
  assert.equal(whisperMenuLabel("Bob", false), "Chuchoter à Bob");
  assert.equal(whisperMenuLabel("Bob", true), "Arrêter de chuchoter à Bob");
});

test("the overlay roster lists the call members, self first, with speaking, mute and whisper marks", () => {
  assert.deepEqual(overlayRoster(roster({ connected: false })), []);
  assert.deepEqual(overlayRoster(roster({ channelId: null })), []);

  const listed = overlayRoster(
    roster({
      speaking: { [BOB]: true, [CAROL]: true },
      voiceStates: {
        [ME]: presence("10"),
        [BOB]: presence("10", { deafened: true }),
        [CAROL]: presence("10", { serverMuted: true }),
        "4": presence("11"),
      },
      whisperFrom: [BOB],
    }),
  );
  assert.deepEqual(
    listed.map((entry) => entry.name),
    ["Moi", "Bob", "Carol"],
  );
  assert.deepEqual(listed[1], {
    id: BOB,
    name: "Bob",
    avatar: null,
    speaking: true,
    muted: false,
    deafened: true,
    whispering: true,
    streaming: false,
    video: false,
  });
  assert.equal(listed[2].speaking, false);
  assert.equal(listed[2].muted, true);
  assert.equal(listed[0].whispering, false);
  assert.equal(overlayRoster(roster({ whisperTargets: [BOB] }))[0].whispering, true);

  const crowd: Record<string, OverlayPresence> = {};
  for (let index = 0; index < OVERLAY_LIMIT + 5; index += 1) {
    crowd[String(50 + index)] = presence("10");
  }
  assert.equal(overlayRoster(roster({ voiceStates: crowd })).length, OVERLAY_LIMIT);
});

test("the overlay page reads its snapshot defensively and labels each row", () => {
  const empty = readSnapshot(null);
  assert.equal(empty.locked, true);
  assert.deepEqual(empty.participants, []);
  assert.equal(empty.channel, null);
  assert.equal(empty.widgets.voice, true);
  const snapshot = readSnapshot({
    locked: false,
    participants: [
      { id: BOB, name: "Bob Martin", avatar: "https://pi.example/a.png", speaking: true, whispering: true },
      { id: 4, name: "rejeté" },
      { id: CAROL, name: "Carol", muted: true, deafened: "oui" },
    ],
  });
  assert.equal(snapshot.locked, false);
  assert.equal(snapshot.participants.length, 2);
  assert.equal(snapshot.participants[1].deafened, false);
  assert.equal(describeRow(snapshot.participants[0]), "Bob Martin, parle, chuchote");
  assert.equal(describeRow(snapshot.participants[1]), "Carol, micro coupé");
  assert.equal(initialsOf("Bob Martin"), "BM");
  assert.equal(initialsOf("   "), "?");
  const tone = toneOf(BOB);
  assert.ok(Number.isInteger(tone) && tone >= 0 && tone < OVERLAY_TONES);
  assert.equal(toneOf(BOB), tone);
});

test("the whisper chime is a subtle sound with its own signature", () => {
  assert.ok(SOUND_EVENTS.includes("whisper"));
  assert.equal(SOUND_LABELS.whisper, "Quelqu'un me chuchote");
  for (const profile of ["crystal", "soft", "minimal"] as const) {
    const signatures = SOUND_EVENTS.map((event) => soundSignature(profile, event));
    assert.equal(new Set(signatures).size, SOUND_EVENTS.length, profile);
    const recipe = soundRecipe(profile, "whisper");
    assert.ok(recipe.voices.every((voice) => voice.peak <= 0.03), profile);
    assert.ok(recipe.length < 0.4, profile);
  }
});
