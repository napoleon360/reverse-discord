import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { PROFILES } from "../src/lib/sharePresets.ts";
import type { ShareProfile } from "../src/lib/sharePresets.ts";
import { readCodecUpdates, readLimits, readSfuStats } from "../src/lib/sfuStats.ts";
import { PREVIEW_FIRST_DELAY_MS, PREVIEW_SPACING_MS, firstPreviewDelay } from "../src/lib/voicePro.ts";
import { instanceCapped, lighterProfile, presetVerdict, probeEncoders, recordUplink, uploadKbps } from "../src/lib/sharePresets.ts";
import type { PresetLimits } from "../src/lib/sharePresets.ts";
import { SHARE_PROFILES, assembleShareProfile, pickerDefaults } from "../src/lib/shareProfile.ts";
import { ADVICE_AFTER, AdviceTracker, highLayerActive, profileLabel } from "../src/lib/sharePresets.ts";
import {
  VIEWER_QUALITIES,
  VIEWER_QUALITY_LABELS,
  preferredQuality,
  rememberQuality,
  shownQuality,
  viewerQuality,
} from "../src/lib/streamQualityPref.ts";
import {
  CODEC_PREFERENCE,
  SIMULCAST_SEND,
  bestCodec,
  codecLabel,
  codecOf,
  codecSupport,
  encoderKind,
  encoderLabel,
  listedCodecs,
  orderedCapabilities,
  supportsSingleLayerModes,
} from "../src/lib/videoCodecs.ts";

function source(path: string): string {
  return readFileSync(new URL(path, import.meta.url), "utf8");
}

const CHROME_VIDEO = [
  { mimeType: "video/VP8", scalabilityModes: ["L1T1", "L1T2", "L1T3"] },
  { mimeType: "video/rtx" },
  { mimeType: "video/H264", sdpFmtpLine: "profile-level-id=42001f" },
  { mimeType: "video/H264", sdpFmtpLine: "profile-level-id=640034" },
  { mimeType: "video/VP9", scalabilityModes: ["L1T1", "L3T3"] },
  { mimeType: "video/AV1", scalabilityModes: ["L1T1"] },
  { mimeType: "video/red" },
  { mimeType: "video/ulpfec" },
];

const SERVER_PLANS: Record<ShareProfile, [number, number, number]> = {
  "720p30": [300, 2_500, 2_500],
  "720p60": [500, 4_000, 4_000],
  "1080p30": [300, 2_500, 6_000],
  "1080p60": [500, 3_000, 8_000],
  "1440p30": [400, 2_500, 8_000],
  "1440p60": [500, 3_000, 12_000],
  "2160p30": [600, 3_000, 14_000],
  "2160p60": [800, 4_500, 20_000],
};

class MemoryStorage {
  values = new Map<string, string>();
  getItem(key: string): string | null {
    return this.values.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.values.set(key, value);
  }
}

test("codecs are listed in the AV1, VP9, H.265, H.264, VP8 order from the real capabilities", () => {
  assert.deepEqual(CODEC_PREFERENCE, ["av1", "vp9", "h265", "h264", "vp8"]);
  assert.deepEqual(listedCodecs(CHROME_VIDEO), ["av1", "vp9", "h264", "vp8"]);
  assert.deepEqual(listedCodecs([]), []);
  assert.deepEqual(listedCodecs(undefined), []);
  assert.equal(codecOf("video/H265"), "h265");
  assert.equal(codecOf("video/rtx"), null);
  const support = codecSupport([...CHROME_VIDEO, { mimeType: "video/H265" }], [...CHROME_VIDEO, { mimeType: "video/H265" }]);
  assert.deepEqual(SIMULCAST_SEND, ["h264", "vp8"]);
  assert.deepEqual(
    support,
    { send: ["h264", "vp8"], receive: ["av1", "vp9", "h265", "h264", "vp8"] },
    "AV1, VP9 and H.265 are decoded but never sent: Chrome only sends their low layer through the relay",
  );
  assert.equal(bestCodec(support), "h264");
  const struggling = codecSupport(CHROME_VIDEO, CHROME_VIDEO, new Set(["av1"]));
  assert.deepEqual(struggling.send, ["vp8"], "an encoder that is not smooth is never offered, VP8 stays as the floor");
  assert.equal(bestCodec({ send: [], receive: [] }), "vp8");
  assert.equal(codecLabel("h265"), "H.265");
  assert.equal(codecLabel("video/AV1"), "AV1");
  assert.equal(codecLabel(null), "—");
});

test("codec preferences put the agreed codec first, keep repair packets and drop what is not allowed", () => {
  const ordered = orderedCapabilities(CHROME_VIDEO, ["av1", "vp9", "h264", "vp8"], "vp9").map((entry) => entry.mimeType);
  assert.deepEqual(ordered, ["video/VP9", "video/AV1", "video/H264", "video/H264", "video/VP8", "video/rtx"]);
  const fallback = orderedCapabilities(CHROME_VIDEO, ["vp8"], "av1").map((entry) => entry.mimeType);
  assert.deepEqual(fallback, ["video/VP8", "video/rtx"], "a codec outside the allowed list is never put first");
  assert.deepEqual(orderedCapabilities([{ mimeType: "video/rtx" }], ["vp8"], null), []);
  assert.ok(supportsSingleLayerModes(CHROME_VIDEO));
  assert.ok(!supportsSingleLayerModes([{ mimeType: "video/VP8" }]));
});

test("the encoder is shown as GPU or CPU from getStats", () => {
  assert.equal(encoderKind({ powerEfficientEncoder: true, encoderImplementation: "libvpx" }), "gpu");
  assert.equal(encoderKind({ encoderImplementation: "NVENC" }), "gpu");
  assert.equal(encoderKind({ encoderImplementation: "MediaFoundationVideoEncodeAccelerator" }), "gpu");
  assert.equal(encoderKind({ encoderImplementation: "SimulcastEncoderAdapter (libvpx, libvpx, libvpx)" }), "cpu");
  assert.equal(encoderKind({ powerEfficientEncoder: false }), "cpu");
  assert.equal(encoderKind({}), null);
  assert.equal(encoderLabel("gpu"), "Carte graphique (matériel)");
  assert.equal(encoderLabel("cpu"), "Processeur (logiciel)");
  assert.equal(encoderLabel(null), "Inconnu");
});

test("every preset sends three layers whose bitrates match the relay plans", () => {
  assert.deepEqual(Object.keys(PROFILES).sort(), [...SHARE_PROFILES].sort());
  for (const profile of SHARE_PROFILES) {
    const plan = PROFILES[profile];
    assert.equal(plan.layers.length, 3, profile);
    assert.equal(`${plan.height}p${plan.fps}`, profile);
    assert.deepEqual(
      plan.layers.map((layer) => layer.maxBitrate / 1000),
      SERVER_PLANS[profile],
      profile,
    );
    const low = plan.height / plan.layers[0].scale;
    assert.ok(low >= 240 && low <= 480, `${profile} low ${low}`);
    assert.ok(plan.layers.every((layer) => layer.fps <= plan.fps && layer.scale >= 1));
    assert.ok(plan.layers[0].maxBitrate <= plan.layers[1].maxBitrate && plan.layers[1].maxBitrate <= plan.layers[2].maxBitrate);
  }
  for (const profile of ["1080p30", "1080p60", "1440p30", "1440p60", "2160p30", "2160p60"] as const) {
    const plan = PROFILES[profile];
    assert.equal(plan.height / plan.layers[1].scale, 720, profile);
    assert.equal(plan.layers[2].scale, 1, profile);
    assert.ok(highLayerActive(profile));
  }
  assert.ok(!highLayerActive("720p60"));
  assert.equal(PROFILES["2160p60"].width, 3840);
  assert.equal(uploadKbps("2160p60"), 25_300);
  assert.equal(uploadKbps("720p30"), 2_800);
});

test("the picker assembles 4K presets at 30 and 60 frames per second", () => {
  assert.deepEqual(assembleShareProfile("2160p", 60, false), {
    profile: "2160p60",
    resolution: "2160p",
    fps: 60,
    width: 3840,
    height: 2160,
    audio: false,
  });
  assert.equal(assembleShareProfile("1440p", 30, true).profile, "1440p30");
  assert.equal(assembleShareProfile("720p", 60, true).profile, "720p60");
  assert.deepEqual(pickerDefaults("2160p30"), { resolution: "2160p", fps: 30 });
  assert.deepEqual(pickerDefaults("1440p30"), { resolution: "1440p", fps: 30 });
  assert.equal(profileLabel("2160p60"), "4K · 60 i/s");
  assert.equal(profileLabel("1080p30"), "1080p · 30 i/s");
});

test("presets are offered only when the source, the encoder and the measured uplink hold them", () => {
  const open: PresetLimits = { sourceWidth: null, sourceHeight: null, smooth: {}, uplinkKbps: null };
  for (const profile of SHARE_PROFILES) {
    assert.ok(presetVerdict(profile, open).allowed, profile);
  }
  const small = presetVerdict("2160p60", { ...open, sourceWidth: 2560, sourceHeight: 1440 });
  assert.equal(small.allowed, false);
  assert.match(small.reason ?? "", /2560×1440/);
  assert.ok(presetVerdict("1440p60", { ...open, sourceWidth: 2560, sourceHeight: 1440 }).allowed);
  assert.ok(presetVerdict("2160p30", { ...open, sourceWidth: 3840, sourceHeight: 1600 }).allowed, "an ultrawide source is wider than 4K");
  const slow = presetVerdict("2160p60", { ...open, smooth: { "2160p60": false } });
  assert.equal(slow.allowed, false);
  assert.match(slow.reason ?? "", /encodeur/);
  const thin = presetVerdict("1440p60", { ...open, uplinkKbps: 10_000 });
  assert.equal(thin.allowed, false);
  assert.match(thin.reason ?? "", /10 Mbit\/s/);
  assert.ok(presetVerdict("1080p30", { ...open, uplinkKbps: 10_400 }).allowed);
  assert.ok(presetVerdict("720p60", { ...open, uplinkKbps: 10_000 }).allowed);
  assert.ok(presetVerdict("720p30", { sourceWidth: 320, sourceHeight: 200, smooth: { "720p30": false }, uplinkKbps: 1 }).allowed, "the lightest preset always stays");
  assert.equal(lighterProfile("2160p60"), "1440p60");
  assert.equal(lighterProfile("1440p30"), "1080p30");
  assert.equal(lighterProfile("720p30"), null);
});

test("the uplink only gates presets once the link itself is proven to be the limit", () => {
  assert.equal(recordUplink(null, 2_600, false), null, "an estimate that follows a light stream proves nothing");
  assert.equal(recordUplink(null, 9_000, true), 9_000, "a bandwidth-limited encoder pins the uplink");
  assert.equal(recordUplink(9_000, 7_000, true), 9_000);
  assert.equal(recordUplink(9_000, 14_000, false), 14_000, "a higher estimate later lifts the limit");
  assert.equal(recordUplink(9_000, 4_000, false), 9_000);
  assert.equal(recordUplink(9_000, null, true), 9_000);
  assert.equal(recordUplink(null, 0, true), null);
});

test("the encoder probe asks every codec until one is smooth", async () => {
  const asked: string[] = [];
  const verdicts = await probeEncoders(["1080p60", "2160p60"], ["av1", "vp8"], async (config) => {
    asked.push(`${config.video.contentType}@${config.video.height}`);
    const smooth = config.video.height <= 1080 && config.video.contentType === "video/vp8";
    return { supported: true, smooth, powerEfficient: false };
  });
  assert.deepEqual(verdicts, { "1080p60": true, "2160p60": false });
  assert.deepEqual(asked, ["video/av1@1080", "video/vp8@1080", "video/av1@2160", "video/vp8@2160"]);
  assert.deepEqual(await probeEncoders(["1080p60"], ["vp8"], null), {});
  const failing = await probeEncoders(["1080p60"], ["vp8"], async () => {
    throw new Error("refusé");
  });
  assert.deepEqual(failing, {}, "a probe that always fails blocks nothing");
});

test("the viewer quality menu offers Auto, Haute, Moyenne and Économie de données and remembers the choice per account", () => {
  assert.deepEqual(VIEWER_QUALITIES, ["auto", "high", "medium", "data_saver"]);
  assert.deepEqual(VIEWER_QUALITIES.map((quality) => VIEWER_QUALITY_LABELS[quality]), ["Auto", "Haute", "Moyenne", "Économie de données"]);
  assert.equal(viewerQuality("medium"), "medium");
  assert.equal(viewerQuality("1440p60"), null);
  assert.equal(shownQuality("1440p60"), "high");
  assert.equal(shownQuality("720p60"), "medium");
  const storage = new MemoryStorage();
  assert.equal(preferredQuality("42", storage), "auto");
  assert.ok(rememberQuality("42", "data_saver", storage));
  assert.equal(preferredQuality("42", storage), "data_saver");
  assert.equal(preferredQuality("43", storage), "auto", "another account on the same device keeps its own choice");
  assert.ok(!rememberQuality(null, "high", storage));
  assert.ok(!rememberQuality("../x", "high", storage));
  storage.setItem("rcord.streamQuality.44", "4320p60");
  assert.equal(preferredQuality("44", storage), "auto");
  assert.equal(preferredQuality("42", null), "auto");
});

test("relay stats, codec updates and limits are read defensively", () => {
  const stats = readSfuStats({
    user_id: "2",
    downlink_kbps: 4_200,
    loss_permille: 35,
    budget_kbps: null,
    watching: [
      { user_id: "1", source: "screen", quality: "high", layer: "high", codec: "av1", frames: 5 },
      { user_id: 1, source: "screen" },
      { user_id: "3", source: "hologram" },
    ],
    publishing: [
      { source: "screen", track: "video", codec: "vp8", layers: ["low", "mid", "bogus"], layer_kbps: [300, 2500, -1], audience: [1, 0, 2], capped: ["high"] },
      { source: "screen", track: "audio" },
    ],
  });
  assert.equal(stats.downlinkKbps, 4_200);
  assert.equal(stats.lossPermille, 35);
  assert.equal(stats.budgetKbps, null);
  assert.deepEqual(stats.watching, [{ userId: "1", source: "screen", quality: "high", layer: "high", codec: "av1" }]);
  assert.deepEqual(stats.publishing, [
    { source: "screen", codec: "vp8", layers: ["low", "mid"], layerKbps: [300, 2500], audience: [1, 0, 2], capped: ["high"] },
  ]);
  assert.deepEqual(readSfuStats(null), { downlinkKbps: null, lossPermille: null, budgetKbps: null, watching: [], publishing: [] });
  assert.deepEqual(readCodecUpdates([{ channel_id: "9", source: "screen", codec: "vp9" }, { channel_id: "9", source: "screen", codec: "mpeg2" }]), [
    { channel_id: "9", source: "screen", codec: "vp9" },
  ]);
  assert.deepEqual(readLimits({ layer_kbps: 8000 }), { layer_kbps: 8000, egress_kbps: null });
  assert.deepEqual(readLimits("x"), { layer_kbps: null, egress_kbps: null });
});

test("the streamer is warned when nobody receives the high layer or the encoder struggles", () => {
  const tracker = new AdviceTracker();
  const starving = { profile: "1440p60" as const, audience: [2, 0, 0], limitation: null, encoder: "gpu" as const };
  for (let round = 1; round < ADVICE_AFTER; round += 1) {
    assert.equal(tracker.observe(starving), null, `round ${round}`);
  }
  const warned = tracker.observe(starving);
  assert.equal(warned?.kind, "audience");
  assert.equal(warned?.lighter, "1080p60");
  assert.match(warned?.text ?? "", /Aucun de vos 2 spectateurs/);
  assert.match(warned?.text ?? "", /qualité réduite à leur demande/, "a viewer who picked a lower quality is not blamed on the network");
  assert.equal(tracker.observe({ ...starving, audience: [1, 0, 1] }), null, "one viewer on the high layer clears the warning");
  const lone = new AdviceTracker();
  for (let round = 0; round < ADVICE_AFTER; round += 1) {
    lone.observe({ ...starving, audience: [0, 1, 0] });
  }
  const single = lone.observe({ ...starving, audience: [0, 1, 0] })?.text ?? "";
  assert.match(single, /Votre spectateur ne reçoit pas/);
  assert.match(single, /qualité réduite à sa demande/);
  const quiet = new AdviceTracker();
  for (let round = 0; round < 5; round += 1) {
    assert.equal(quiet.observe({ ...starving, audience: [0, 0, 0] }), null, "no viewer, no warning");
    assert.equal(quiet.observe({ ...starving, profile: "720p60", audience: [2, 0, 0] }), null, "720p has no high layer");
  }
  const cpu = new AdviceTracker();
  let advice = null;
  for (let round = 0; round < ADVICE_AFTER; round += 1) {
    advice = cpu.observe({ profile: "2160p60", audience: [0, 0, 1], limitation: "cpu", encoder: "cpu" });
  }
  assert.equal(advice?.kind, "encoder");
  assert.equal(advice?.lighter, "1440p60");
  assert.match(advice?.text ?? "", /encodage logiciel/);
  cpu.reset();
  assert.equal(cpu.observe({ profile: "2160p60", audience: [0, 0, 1], limitation: "cpu", encoder: "cpu" }), null);
});

test("the client wiring sends the codecs, adopts the agreed one and keeps the new code out of the startup chunk", () => {
  const rtc = source("../src/lib/webrtc.ts");
  assert.match(rtc, /request\.codecs = support;/);
  assert.match(rtc, /scalabilityMode = "L1T1"/);
  assert.match(rtc, /degradationPreference =/);
  assert.match(rtc, /export function adoptCodec\(/);
  const store = source("../src/lib/store.ts");
  assert.match(store, /event === "VOICE_CODEC_UPDATE"/);
  const session = source("../src/lib/voiceSession.ts");
  assert.match(session, /media\.preferredQuality\(/);
  assert.match(session, /negotiate: media\.negotiateSfu,/);
  assert.doesNotMatch(source("../src/lib/api.ts"), /export async function negotiateSfu/);
  const cinema = source("../src/components/CinemaStage.svelte");
  assert.match(cinema, /VIEWER_QUALITIES\.map/);
  assert.match(cinema, /rememberQuality\(/);
  const details = source("../src/components/VoiceDetails.svelte");
  assert.match(details, /<VoiceStreamStats \/>/);
  const picker = source("../src/components/ScreenPickerModal.svelte");
  assert.match(picker, /presetVerdict\(/);
  assert.match(picker, /probeEncoders\(SHARE_PROFILES, SIMULCAST_SEND\)/);
});

test("a share restarted right after a preview upload waits for the server spacing before the next preview", () => {
  assert.equal(firstPreviewDelay(null, 50_000), PREVIEW_FIRST_DELAY_MS);
  assert.equal(firstPreviewDelay(44_000, 50_000), PREVIEW_SPACING_MS - 6_000);
  assert.equal(firstPreviewDelay(10_000, 50_000), PREVIEW_FIRST_DELAY_MS);
  assert.equal(firstPreviewDelay(49_000, 50_000), 9_000);
});

test("every encoding stays under the per-layer ceiling the instance announces, so the relay never drops the high layer", () => {
  assert.equal(instanceCapped(20_000_000, null), 20_000_000);
  assert.equal(instanceCapped(20_000_000, 8_000), 8_000_000);
  assert.equal(instanceCapped(300_000, 8_000), 300_000);
  assert.equal(instanceCapped(500_000, 0), 500_000);
  assert.equal(instanceCapped(500_000, 100), 100_000);
  const rtc = source("../src/lib/webrtc.ts");
  assert.match(rtc, /return instanceCapped\(scaledBitrate\(bitrate, videoSaver\), layerCapKbps\);/);
  assert.equal(rtc.match(/layerCapKbps = answer\.limits\.layer_kbps;/g)?.length, 2);
});
