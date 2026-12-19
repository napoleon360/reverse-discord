import assert from "node:assert/strict";
import { createHash, randomBytes } from "node:crypto";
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
