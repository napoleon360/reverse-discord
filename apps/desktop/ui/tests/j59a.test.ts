import assert from "node:assert/strict";
import { createDecipheriv, createHash, randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  SEALED_BROKEN,
  SEALED_HEADER_BYTES,
  SEALED_RECORD_MIN_BYTES,
  SEALED_TAG_BYTES,
  SealedReader,
  SealedWriter,
  Sha256,
  newSealPlan,
  recordCount,
  sealedDigest,
  sealedLength,
  toHex,
} from "../src/lib/chunkCrypto.ts";
import type { OpenPlan, SealPlan } from "../src/lib/chunkCrypto.ts";
import { encodeBase64url, readEnvelope } from "../src/lib/e2ee.ts";
import { prunedRemembered, readRemembered, restoredSpoiler, withSpoiler } from "../src/lib/transferMemory.ts";

const RECORD = SEALED_RECORD_MIN_BYTES;
const DM = "1234567890123456789";

function plainOf(size: number): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(size);
  bytes.set(randomBytes(size));
  return bytes;
}

function sourceOf(bytes: Uint8Array<ArrayBuffer>) {
  return async (start: number, end: number): Promise<Uint8Array<ArrayBuffer>> => bytes.slice(start, end);
}

async function sealAll(plan: SealPlan, plain: Uint8Array<ArrayBuffer>, step = 100_003): Promise<Uint8Array<ArrayBuffer>> {
  const writer = new SealedWriter(plan);
  const out = new Uint8Array(writer.length);
  for (let start = 0; start < writer.length; start += step) {
    out.set(await writer.range(sourceOf(plain), start, start + step), start);
  }
  return out;
}

function openPlan(plan: SealPlan, sealed: Uint8Array, overrides: Partial<OpenPlan> = {}): OpenPlan {
  return {
    key: plan.key,
    iv: plan.iv,
    fid: plan.fid,
    record: plan.record,
    dmId: plan.dmId,
    size: plan.size,
    digest: new Uint8Array(createHash("sha256").update(sealed).digest()),
    ...overrides,
  };
}

async function openAll(plan: OpenPlan, sealed: Uint8Array, piece = 7_919): Promise<Uint8Array> {
  const reader = new SealedReader(plan);
  const parts: Uint8Array[] = [];
  for (let start = 0; start < sealed.length; start += piece) {
    parts.push(...(await reader.push(sealed.slice(start, start + piece))));
  }
  await reader.finish();
  const total = parts.reduce((sum, part) => sum + part.length, 0);
  const out = new Uint8Array(total);
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}

test("the incremental SHA-256 matches the reference vectors and any split", () => {
  const vector = (text: string): string => {
    const hash = new Sha256();
    hash.update(new TextEncoder().encode(text));
    return toHex(hash.digest());
  };
  assert.equal(vector(""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
  assert.equal(vector("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
  assert.equal(
    vector("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
    "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
  );
  const million = new Sha256();
  const block = new TextEncoder().encode("a".repeat(1000));
  for (let round = 0; round < 1000; round += 1) {
    million.update(block);
  }
  assert.equal(toHex(million.digest()), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
  for (const size of [1, 55, 56, 63, 64, 65, 119, 120, 1000, 70_001]) {
    const bytes = randomBytes(size);
    const cut = Math.floor(size / 3);
    const hash = new Sha256();
    hash.update(bytes.subarray(0, cut));
    hash.update(bytes.subarray(cut, cut + 1));
    hash.update(bytes.subarray(cut + 1));
    assert.equal(toHex(hash.digest()), createHash("sha256").update(bytes).digest("hex"), `size ${size}`);
  }
});

test("a sealed file has a header, one tag per record and opens back in any piece size", async () => {
  const plain = plainOf(3 * RECORD + 1_234);
  const plan = newSealPlan(DM, plain.length, RECORD);
  assert.equal(recordCount(plain.length, RECORD), 4);
  assert.equal(sealedLength(plain.length, RECORD), SEALED_HEADER_BYTES + plain.length + 4 * SEALED_TAG_BYTES);
  const sealed = await sealAll(plan, plain);
  const again = await sealAll(plan, plain, 4_096);
  assert.deepEqual(again, sealed, "any range of the sealed stream is the same bytes");
  assert.deepEqual(await openAll(openPlan(plan, sealed), sealed), plain);
  assert.deepEqual(await openAll(openPlan(plan, sealed), sealed, sealed.length), plain);
  const writer = new SealedWriter(plan);
  const digest = await sealedDigest(writer, sourceOf(plain), 50_000);
  assert.equal(toHex(digest), createHash("sha256").update(sealed).digest("hex"));
  const empty = newSealPlan(DM, 0, RECORD);
  const nothing = await sealAll(empty, new Uint8Array(0));
  assert.equal(nothing.length, SEALED_HEADER_BYTES + SEALED_TAG_BYTES);
  assert.equal((await openAll(openPlan(empty, nothing), nothing)).length, 0);
});

test("a truncated, extended, reordered or tampered sealed file is refused", async () => {
  const plain = plainOf(3 * RECORD + 77);
  const plan = newSealPlan(DM, plain.length, RECORD);
  const sealed = await sealAll(plan, plain);
  const span = RECORD + SEALED_TAG_BYTES;
  const refused = async (bytes: Uint8Array, overrides: Partial<OpenPlan> = {}, label = ""): Promise<void> => {
    await assert.rejects(openAll(openPlan(plan, sealed, overrides), bytes), { message: SEALED_BROKEN }, label);
  };
  await refused(sealed.slice(0, sealed.length - 1), {}, "one byte missing");
  await refused(sealed.slice(0, SEALED_HEADER_BYTES + 3 * span), {}, "the last record missing");
  const extended = new Uint8Array(sealed.length + 1);
  extended.set(sealed, 0);
  await refused(extended, {}, "a trailing byte");
  const swapped = sealed.slice();
  swapped.set(sealed.subarray(SEALED_HEADER_BYTES + span, SEALED_HEADER_BYTES + 2 * span), SEALED_HEADER_BYTES);
  swapped.set(sealed.subarray(SEALED_HEADER_BYTES, SEALED_HEADER_BYTES + span), SEALED_HEADER_BYTES + span);
  await refused(swapped, { digest: new Uint8Array(createHash("sha256").update(swapped).digest()) }, "two records swapped");
  const flipped = sealed.slice();
  flipped[SEALED_HEADER_BYTES + span + 10] ^= 0x01;
  await refused(flipped, { digest: new Uint8Array(createHash("sha256").update(flipped).digest()) }, "a flipped bit");
  const renamed = sealed.slice();
  renamed[9] ^= 0xff;
  await refused(renamed, { digest: new Uint8Array(createHash("sha256").update(renamed).digest()) }, "another file id");
  await refused(sealed, { dmId: "9876543210987654321" }, "another conversation");
  await refused(sealed, { digest: new Uint8Array(32) }, "a wrong digest");
  const shortened = sealed.slice(0, SEALED_HEADER_BYTES + 2 * span);
  await assert.rejects(
    openAll(
      openPlan(plan, sealed, {
        size: 2 * RECORD,
        digest: new Uint8Array(createHash("sha256").update(shortened).digest()),
      }),
      shortened,
    ),
    { message: SEALED_BROKEN },
    "a file cut on a record boundary still lacks its last-record mark",
  );
  const stranger = newSealPlan(DM, plain.length, RECORD);
  await refused(sealed, { key: stranger.key }, "another key");
});

test("a chunked descriptor is read back from the envelope and malformed ones are dropped", () => {
  const base = {
    id: "123456789012345678",
    key: encodeBase64url(new Uint8Array(32)),
    iv: encodeBase64url(new Uint8Array(12)),
    name: "film.mkv",
    type: "video/x-matroska",
    size: 300 * 1024 * 1024,
    digest: encodeBase64url(new Uint8Array(32)),
  };
  const chunked = { ...base, format: 2, fid: encodeBase64url(new Uint8Array(16).fill(7)), chunk: 1024 * 1024 };
  const read = readEnvelope(JSON.stringify({ v: 2, text: "", files: [chunked] }));
  assert.equal(read?.files[0].format, 2);
  assert.equal(read?.files[0].chunk, 1024 * 1024);
  assert.equal(readEnvelope(JSON.stringify({ v: 2, text: "", files: [base] }))?.files[0].format, undefined);
  for (const broken of [
    { ...chunked, fid: encodeBase64url(new Uint8Array(15)) },
    { ...chunked, chunk: 1024 },
    { ...chunked, chunk: 8 * 1024 * 1024 },
    { ...chunked, chunk: 1.5 },
  ]) {
    assert.equal(readEnvelope(JSON.stringify({ v: 2, text: "", files: [broken] })), null);
  }
});

test("each record is sealed under the file nonce xored with its number and bound to its place", async () => {
  const plain = plainOf(2 * RECORD + 500);
  const plan = newSealPlan(DM, plain.length, RECORD);
  const sealed = await sealAll(plan, plain);
  const header = sealed.subarray(0, SEALED_HEADER_BYTES);
  assert.deepEqual([...header.subarray(0, 4)], [...new TextEncoder().encode("RCF2")]);
  assert.equal(new DataView(header.buffer, header.byteOffset).getUint32(4), RECORD);
  assert.deepEqual(header.subarray(8, 24), plan.fid);
  const count = recordCount(plain.length, RECORD);
  const nonces = new Set<string>();
  for (let index = 0; index < count; index += 1) {
    const start = SEALED_HEADER_BYTES + index * (RECORD + SEALED_TAG_BYTES);
    const length = Math.min(RECORD, plain.length - index * RECORD);
    const nonce = Buffer.from(plan.iv);
    const counter = Buffer.alloc(8);
    counter.writeBigUInt64BE(BigInt(index));
    for (let at = 0; at < 8; at += 1) {
      nonce[4 + at] ^= counter[at];
    }
    nonces.add(nonce.toString("hex"));
    const place = Buffer.alloc(9);
    place.writeBigUInt64BE(BigInt(index));
    place[8] = index === count - 1 ? 1 : 0;
    const decipher = createDecipheriv("aes-256-gcm", plan.key, nonce);
    decipher.setAAD(Buffer.concat([Buffer.from(`rcord-file-v2:${DM}:`), header, place]));
    decipher.setAuthTag(sealed.subarray(start + length, start + length + SEALED_TAG_BYTES));
    const opened = Buffer.concat([decipher.update(sealed.subarray(start, start + length)), decipher.final()]);
    assert.deepEqual(new Uint8Array(opened), plain.subarray(index * RECORD, index * RECORD + length), `record ${index}`);
  }
  assert.equal(nonces.size, count, "no two records share a nonce");
});

test("the spoiler chosen for a large upload is kept in the resume list and wins over the declaration", () => {
  const list = readRemembered(
    JSON.stringify([
      { id: "1", place: "#general", guildId: "9" },
      { id: "2", place: "#films", guildId: "9", spoiler: true },
      { id: "3", place: "#x", guildId: null, spoiler: "oui" },
      { id: 4, place: "#y", guildId: null },
    ]),
  );
  assert.deepEqual(
    list.map((entry) => entry.id),
    ["1", "2"],
  );
  assert.deepEqual(readRemembered("pas du json"), []);
  assert.deepEqual(readRemembered(null), []);
  const marked = withSpoiler(list, "1", true);
  assert.equal(marked[0].spoiler, true);
  assert.equal(marked[1].spoiler, true);
  assert.equal(withSpoiler(marked, "2", false)[1].spoiler, false);
  assert.deepEqual(readRemembered(JSON.stringify(marked)), marked, "the mark survives a reload");
  assert.equal(restoredSpoiler(marked[0], false, null), true, "a box ticked after the session opened survives F5");
  assert.equal(restoredSpoiler({ ...marked[1], spoiler: false }, true, { spoiler: true }), false, "an explicit untick wins");
  assert.equal(restoredSpoiler(list[0], true, null), true, "without a mark, the declared spoiler holds");
  assert.equal(restoredSpoiler(list[0], false, { spoiler: true }), true, "without a mark, a veiled file stays veiled");
  assert.equal(restoredSpoiler(list[0], false, null), false);
});

test("the composer hands its spoiler choice to the transfer engine and reads the veil from the stored file", () => {
  const source = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8").replace(/\r\n/g, "\n");
  const composer = source("../src/components/Composer.svelte");
  assert.match(composer, /pending\.transfer = transfer;\n\s+carrySpoiler\(transfer, pending\.spoiler\);/);
  assert.match(composer, /found\.spoiler = spoiler;\n\s+carrySpoiler\(found\.transfer, spoiler\);/);
  assert.match(composer, /spoiler: entry\.spoiler,\n\s+serverSpoiler: ready\?\.spoiler === true,/);
  assert.match(composer, /loaded\.markTransferSpoiler\(transfer, spoiler\)/);
  const engine = source("../src/lib/transfers.ts");
  assert.match(engine, /spoiler: run\.plan === null && \(entryOf\(key\)\?\.spoiler \?\? entry\.spoiler\)/);
  assert.match(engine, /spoiler: entryOf\(key\)\?\.spoiler \?\? entry\.spoiler \}\);/);
  assert.match(engine, /spoiler: restoredSpoiler\(memory, session\.spoiler, done\)/);
  assert.match(engine, /writeRemembered\(withSpoiler\(remembered\(\), sessionId, spoiler\)\)/);
});

test("the remaining space follows the uploads of the batch and the transfer summary announces no running percentage", () => {
  const source = (path: string): string => readFileSync(new URL(path, import.meta.url), "utf8").replace(/\r\n/g, "\n");
  const uploads = source("../src/components/ComposerUploads.svelte");
  assert.doesNotMatch(uploads, /onMount/);
  assert.match(uploads, /const footprint = \$derived\(\n\s+`\$\{uploads\.length\}:\$\{uploads\.filter\(\(upload\) => upload\.status !== "uploading"\)\.length\}:\$\{uploads\.filter\(\(upload\) => entryOf\(upload\)\?\.sessionId != null\)\.length\}`,/);
  assert.match(uploads, /\$effect\(\(\) => \{\n\s+void footprint;\n\s+asked \+= 1;\n\s+const ask = asked;\n\s+fetchLimits\(\)/);
  assert.match(uploads, /if \(ask === asked\) \{\n\s+limits = loaded;/);
  const panel = source("../src/components/TransfersPanel.svelte");
  const live = [...panel.matchAll(/<span aria-live="polite">\{(\w+)\}<\/span>/g)].map((match) => match[1]);
  assert.deepEqual(live, ["summary"]);
  const summary = panel.slice(panel.indexOf("const summary"), panel.indexOf("function chooseAgain"));
  assert.doesNotMatch(summary, /overall|%/, "the live summary only changes when a transfer starts, ends or fails");
  assert.match(panel, /<span aria-live="polite">\{summary\}<\/span>\{running\.length > 0 \? ` \u00b7 \$\{overall\} %` : ""\}/);
});

test("restoring the resume list keeps what another tab wrote while the sessions were being read", () => {
  const known = readRemembered(
    JSON.stringify([
      { id: "1", place: "#films", guildId: "9" },
      { id: "2", place: "#general", guildId: "9" },
    ]),
  );
  const current = readRemembered(
    JSON.stringify([
      { id: "1", place: "#films", guildId: "9", spoiler: true },
      { id: "2", place: "#general", guildId: "9" },
      { id: "3", place: "#series", guildId: "9" },
    ]),
  );
  const kept = prunedRemembered(current, known, new Set(["1"]));
  assert.deepEqual(kept, [current[0], current[2]], "a dead session is dropped, a session opened meanwhile is kept");
  assert.equal(restoredSpoiler(kept[0], false, null), true, "a box ticked in another tab during the reading still veils the file after F5");
  assert.deepEqual(prunedRemembered([current[2]], known, new Set(["1", "2"])), [current[2]], "an entry another tab forgot meanwhile stays forgotten");
  const engine = readFileSync(new URL("../src/lib/transfers.ts", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  assert.match(engine, /const current = prunedRemembered\(remembered\(\), known, alive\);\n\s+writeRemembered\(current\);/);
  assert.match(engine, /const memory = current\.find\(\(entry\) => entry\.id === session\.id\);/);
});
