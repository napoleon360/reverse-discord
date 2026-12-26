import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  MINIMAL_RETRY_TEXT,
  PROCESSING_OFF,
  ScreenShareError,
  audioIssueText,
  classifyShareFailure,
  displayMediaOptions,
  failureName,
  isShareError,
  missingAudio,
  parseAudioIssue,
  playbackBlocked,
  shareFailureText,
  shouldRetryMinimal,
} from "../src/lib/shareAudio.ts";

const source = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8");

const VIDEO = { width: { ideal: 1920 }, height: { ideal: 1080 }, frameRate: { ideal: 60, max: 60 } };

test("the first capture asks for the shared window's own sound without any microphone constraint", () => {
  const options = displayMediaOptions(VIDEO, true, "advanced", "any", true);
  assert.deepEqual(options.audio, { restrictOwnAudio: true });
  assert.equal(options.systemAudio, "include");
  assert.equal(options.windowAudio, "window");
  assert.equal(options.selfBrowserSurface, "exclude");
  assert.equal(options.surfaceSwitching, "include");
  assert.deepEqual(options.video, VIDEO);
  const text = JSON.stringify(options);
  for (const constraint of ["echoCancellation", "noiseSuppression", "autoGainControl"]) {
    assert.equal(text.includes(constraint), false, constraint);
  }
});

test("a share without sound excludes every audio surface", () => {
  const options = displayMediaOptions(VIDEO, false, "advanced", "any", true);
  assert.equal(options.audio, false);
  assert.equal(options.systemAudio, "exclude");
  assert.equal(options.windowAudio, "exclude");
});

test("the minimal retry keeps only the sound without the call, the video constraints and never rcord's own tab", () => {
  const audio = { restrictOwnAudio: true };
  assert.deepEqual(displayMediaOptions(VIDEO, true, "minimal", "any", true), { video: VIDEO, audio, selfBrowserSurface: "exclude" });
  assert.deepEqual(displayMediaOptions(VIDEO, false, "minimal", "any", true), { video: VIDEO, audio: false, selfBrowserSurface: "exclude" });
});

test("a one-click retry hints the picker towards the whole screen or a tab", () => {
  const screen = displayMediaOptions(VIDEO, true, "advanced", "monitor", true);
  assert.equal((screen.video as Record<string, unknown>).displaySurface, "monitor");
  const tab = displayMediaOptions(VIDEO, true, "minimal", "browser", true);
  assert.equal((tab.video as Record<string, unknown>).displaySurface, "browser");
  assert.equal("displaySurface" in VIDEO, false);
});

test("only constraint failures with sound requested trigger the automatic minimal retry", () => {
  assert.equal(shouldRetryMinimal("NotReadableError", true, "advanced"), false);
  assert.equal(shouldRetryMinimal("OverconstrainedError", true, "advanced"), true);
  assert.equal(shouldRetryMinimal("TypeError", true, "advanced"), true);
  assert.equal(shouldRetryMinimal("NotReadableError", true, "minimal"), false);
  assert.equal(shouldRetryMinimal("NotReadableError", false, "advanced"), false);
  assert.equal(shouldRetryMinimal("NotAllowedError", true, "advanced"), false);
  assert.equal(MINIMAL_RETRY_TEXT.includes("choisissez de nouveau"), true);
});

test("a NotReadableError with sound no longer reads as a busy microphone", () => {
  const kind = classifyShareFailure("NotReadableError", true);
  assert.equal(kind, "audio_blocked");
  const text = shareFailureText(kind);
  assert.equal(text.includes("Périphérique indisponible"), false);
  assert.equal(text.includes("une fenêtre ou un onglet"), true);
  assert.equal(text.includes("sans le son"), true);
  assert.equal(classifyShareFailure("NotReadableError", false), "source");
  assert.equal(classifyShareFailure("OverconstrainedError", true), "audio");
  assert.equal(classifyShareFailure("NotAllowedError", true), "denied");
  assert.equal(classifyShareFailure("InvalidStateError", false), "activation");
  assert.equal(classifyShareFailure("InvalidStateError", true), "audio");
  assert.equal(classifyShareFailure("SomethingElse", true), "other");
});

test("the typed share error carries its kind and French message", () => {
  const error = new ScreenShareError("audio");
  assert.equal(error.name, "ScreenShareError");
  assert.equal(error.kind, "audio");
  assert.equal(error.message, shareFailureText("audio"));
  assert.equal(isShareError(error), true);
  assert.equal(isShareError(new Error("x")), false);
  assert.equal(failureName({ name: "NotReadableError" }), "NotReadableError");
  assert.equal(failureName("boom"), "");
  assert.equal(failureName(null), "");
});

test("an empty audio list is flagged only when sound was requested", () => {
  const silent = { getAudioTracks: () => [] };
  const sounding = { getAudioTracks: () => [{}] };
  assert.equal(missingAudio(true, silent), true);
  assert.equal(missingAudio(false, silent), false);
  assert.equal(missingAudio(true, sounding), false);
  assert.equal(audioIssueText("no_track").startsWith("Aucune piste audio reçue"), true);
});

test("the desktop capture reasons map to their own explanation", () => {
  for (const issue of ["refused", "busy", "unsupported", "timeout", "inseparable", "failed", "playback"] as const) {
    assert.equal(parseAudioIssue(issue), issue);
    const text = audioIssueText(issue);
    assert.equal(text.length > 20, true);
    assert.equal(text.includes("Le direct continue sans le son"), true, issue);
  }
  assert.equal(parseAudioIssue("other"), null);
  assert.equal(parseAudioIssue(undefined), null);
});

test("processing is switched off after the capture, never passed to getDisplayMedia", () => {
  assert.deepEqual(PROCESSING_OFF, { echoCancellation: false, noiseSuppression: false, autoGainControl: false });
  const rtc = source("../src/lib/webrtc.ts");
  assert.match(rtc, /track\.applyConstraints\(PROCESSING_OFF\)/);
  assert.match(rtc, /displayMediaOptions\(video, withAudio, attempt, surface, separates\)/);
  assert.equal(/getDisplayMedia\(\{/.test(rtc), false);
});

test("the screen sound is published on its own transceiver, in stereo, and heard on its own ear", () => {
  const rtc = source("../src/lib/webrtc.ts");
  assert.match(rtc, /function addScreenOutlet\(link: SfuLink, track: MediaStreamTrack\): void \{\n  const transceiver = link\.connection\.addTransceiver\(track, \{\n    direction: "sendonly"/);
  assert.match(rtc, /listed\.push\(\{ mid, source: "screen", track: "audio" \}\)/);
  assert.match(rtc, /withOpusParams\(answer\.sdp, senderMids\(link\), STEREO_SEND\)/);
  assert.match(rtc, /contentHint = "music"/);
  assert.match(rtc, /listed\.push\(\{ mid, user_id: ear\.userId, source: "screen", track: "audio" \}\)/);
});

test("an autoplay refusal is reported instead of a silent stream", () => {
  assert.equal(playbackBlocked({ name: "NotAllowedError" }), true);
  assert.equal(playbackBlocked({ name: "AbortError" }), false);
  const rtc = source("../src/lib/webrtc.ts");
  assert.match(rtc, /play\(\)\.catch\(\(failure: unknown\) => noteBlocked\(voice, failure\)\)/);
  assert.match(rtc, /export async function resumePlayback/);
  const cinema = source("../src/components/CinemaStage.svelte");
  assert.match(cinema, /Activer le son du stream/);
  assert.match(cinema, /data-testid="stream-sound-unblock"/);
  assert.match(source("../src/components/StreamMiniPlayer.svelte"), /data-testid="stream-mini-unblock"/);
});

test("the picker offers the one-click remedies and a silent fallback never overwrites the saved choice", () => {
  const modal = source("../src/components/ScreenPickerModal.svelte");
  assert.match(modal, /screen-picker-retry-screen/);
  assert.match(modal, /screen-picker-retry-tab/);
  assert.match(modal, /browserShare\("any", false, false\)/);
  assert.match(modal, /screen-picker-audio-hint/);
  const session = source("../src/lib/voiceSession.ts");
  assert.match(session, /options\.audio !== undefined && options\.remember !== false/);
  assert.match(session, /failure\.name === "ScreenShareError"/);
});

test("the desktop share reports why its sound is missing", () => {
  const capture = source("../src/lib/desktopCapture.ts");
  assert.match(capture, /audioIssue: parseAudioIssue\(record\.audio_issue\)/);
  assert.match(capture, /ticket\.audio === null \? \(ticket\.audioIssue \?\? "failed"\) : "playback"/);
});
