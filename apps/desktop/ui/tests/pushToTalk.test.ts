import assert from "node:assert/strict";
import { test } from "node:test";

class FakeElement {}

const scope = globalThis as Record<string, unknown>;
scope.HTMLElement = FakeElement;
scope.HTMLTextAreaElement = class extends FakeElement {};
scope.HTMLSelectElement = class extends FakeElement {};
scope.HTMLInputElement = class extends FakeElement {};
scope.window = new EventTarget();
const page = Object.assign(new EventTarget(), { visibilityState: "visible" });
scope.document = page;

const { installPushToTalk, suspendPushToTalk } = await import("../src/lib/pushToTalk.ts");

type Harness = { changes: boolean[]; enabled: boolean; releaseMs: number };

function install(releaseMs: number) {
  const harness: Harness = { changes: [], enabled: true, releaseMs };
  const machine = installPushToTalk({
    enabled: () => harness.enabled,
    key: () => "Backquote",
    releaseMs: () => harness.releaseMs,
    onChange: (held) => harness.changes.push(held),
  });
  return { harness, machine };
}

function key(type: "keydown" | "keyup", repeat = false): void {
  const event = Object.assign(new Event(type), { code: "Backquote", key: "²", repeat });
  (scope.window as EventTarget).dispatchEvent(event);
}

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

test("a global hold survives the window losing focus or being hidden", async () => {
  const { harness, machine } = install(0);
  machine.press();
  (scope.window as EventTarget).dispatchEvent(new Event("blur"));
  page.visibilityState = "hidden";
  page.dispatchEvent(new Event("visibilitychange"));
  page.visibilityState = "visible";
  assert.deepEqual(harness.changes, [true]);
  machine.lift();
  assert.deepEqual(harness.changes, [true, false]);
  machine.uninstall();
});

test("a hold from the window keyboard is still released by blur", () => {
  const { harness, machine } = install(200);
  key("keydown");
  (scope.window as EventTarget).dispatchEvent(new Event("blur"));
  assert.deepEqual(harness.changes, [true, false]);
  machine.uninstall();
});

test("the release delay applies to a global lift and a new press cancels it", async () => {
  const { harness, machine } = install(40);
  machine.press();
  machine.lift();
  await pause(10);
  machine.press();
  await pause(60);
  assert.deepEqual(harness.changes, [true]);
  machine.lift();
  await pause(60);
  assert.deepEqual(harness.changes, [true, false]);
  machine.uninstall();
});

test("global presses are ignored while suspended or outside a voice channel", () => {
  const { harness, machine } = install(0);
  suspendPushToTalk(true);
  machine.press();
  suspendPushToTalk(false);
  harness.enabled = false;
  machine.press();
  machine.lift();
  assert.deepEqual(harness.changes, []);
  harness.enabled = true;
  machine.press();
  key("keyup");
  assert.deepEqual(harness.changes, [true, false]);
  machine.uninstall();
});

test("window keys keep their original behaviour", async () => {
  const { harness, machine } = install(30);
  key("keydown");
  key("keydown", true);
  key("keyup");
  await pause(10);
  key("keydown");
  await pause(50);
  assert.deepEqual(harness.changes, [true]);
  key("keyup");
  await pause(50);
  assert.deepEqual(harness.changes, [true, false]);
  machine.uninstall();
});

test("pressing and releasing play the push-to-talk cues, but leaving the channel stays silent", async () => {
  const cues: string[] = [];
  const machine = installPushToTalk({
    enabled: () => true,
    key: () => "Backquote",
    releaseMs: () => 30,
    onChange: () => undefined,
    sound: (cue) => cues.push(cue),
  });
  key("keydown");
  key("keydown", true);
  assert.deepEqual(cues, ["ptt_on"]);
  key("keyup");
  assert.deepEqual(cues, ["ptt_on"]);
  await pause(50);
  assert.deepEqual(cues, ["ptt_on", "ptt_off"]);
  machine.press();
  machine.uninstall();
  assert.deepEqual(cues, ["ptt_on", "ptt_off", "ptt_on"]);
});
