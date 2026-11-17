import assert from "node:assert/strict";
import { test } from "node:test";
import { withOpusParams } from "../src/lib/sdp.ts";

const OFFER = [
  "v=0",
  "o=- 1 2 IN IP4 127.0.0.1",
  "s=-",
  "t=0 0",
  "a=group:BUNDLE 0 1 2",
  "m=audio 9 UDP/TLS/RTP/SAVPF 111 0",
  "a=mid:0",
  "a=rtpmap:111 opus/48000/2",
  "a=fmtp:111 minptime=10;useinbandfec=1",
  "a=rtpmap:0 PCMU/8000",
  "m=video 9 UDP/TLS/RTP/SAVPF 96",
  "a=mid:1",
  "a=rtpmap:96 VP8/90000",
  "m=audio 9 UDP/TLS/RTP/SAVPF 109",
  "a=mid:2",
  "a=rtpmap:109 opus/48000/2",
  "",
].join("\r\n");

const STEREO = { stereo: "1", "sprop-stereo": "1", maxaveragebitrate: "96000" };

test("opus parameters are merged into the chosen audio sections only", () => {
  const patched = withOpusParams(OFFER, new Set(["2"]), STEREO);
  const lines = patched.split("\r\n");
  assert.ok(lines.includes("a=fmtp:111 minptime=10;useinbandfec=1"));
  assert.ok(lines.includes("a=fmtp:109 stereo=1;sprop-stereo=1;maxaveragebitrate=96000"));
  assert.equal(lines.indexOf("a=fmtp:109 stereo=1;sprop-stereo=1;maxaveragebitrate=96000"), lines.indexOf("a=rtpmap:109 opus/48000/2") + 1);
  assert.ok(patched.endsWith("\r\n"));
  assert.equal(lines.filter((line) => line.startsWith("m=")).length, 3);
});

test("every audio section can be patched and existing keys are replaced, never duplicated", () => {
  const once = withOpusParams(OFFER, null, { stereo: "1" });
  assert.ok(once.includes("a=fmtp:111 minptime=10;useinbandfec=1;stereo=1"));
  assert.ok(once.includes("a=fmtp:109 stereo=1"));
  const twice = withOpusParams(once, null, { stereo: "0" });
  assert.ok(twice.includes("a=fmtp:111 minptime=10;useinbandfec=1;stereo=0"));
  assert.equal(twice.match(/stereo=/g)?.length, 2);
  assert.ok(!twice.includes("a=rtpmap:96 VP8/90000\r\na=fmtp"));
});

test("unknown mids, video sections and plain line feeds are left as they were", () => {
  assert.equal(withOpusParams(OFFER, new Set(["7"]), STEREO), OFFER);
  assert.equal(withOpusParams(OFFER, new Set(["1"]), STEREO), OFFER);
  const plain = OFFER.replaceAll("\r\n", "\n");
  const patched = withOpusParams(plain, new Set(["0"]), { stereo: "1" });
  assert.ok(!patched.includes("\r"));
  assert.ok(patched.includes("a=fmtp:111 minptime=10;useinbandfec=1;stereo=1\n"));
});
