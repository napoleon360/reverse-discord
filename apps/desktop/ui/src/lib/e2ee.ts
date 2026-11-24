export type PublicJwk = { kty: "EC"; crv: "P-256"; x: string; y: string };

export type PrivateJwk = PublicJwk & { d: string };

export type SealedPayload = { ciphertext: string; nonce: string; sender_key_id: string };

export type Identity = { privateKey: CryptoKey; publicJwk: PublicJwk; keyId: string };

export type SafetyCode = { digits: string; groups: string[]; emojis: string[] };

export type RecoveryFile = {
  v: 1;
  kind: "rcord-e2ee-recovery";
  kdf: "PBKDF2-SHA256";
  iterations: number;
  key_id: string;
  salt: string;
  nonce: string;
  ciphertext: string;
};

export const CURVE = "P-256";
export const NONCE_BYTES = 12;
export const KEY_ID_CHARS = 16;
export const SAFETY_ITERATIONS = 5200;
export const RECOVERY_ITERATIONS = 310_000;
export const RECOVERY_MIN_PASSPHRASE = 10;
export const PLAINTEXT_MAX_CHARS = 4000;
export const SAFETY_EMOJIS: readonly string[] = [
  "🐶", "🐱", "🦊", "🐻", "🐼", "🐨", "🐯", "🦁",
  "🐮", "🐷", "🐸", "🐵", "🐔", "🐧", "🐦", "🦉",
  "🐢", "🐍", "🐙", "🦀", "🐠", "🐬", "🐳", "🦋",
  "🐝", "🐞", "🌵", "🌲", "🌻", "🍀", "🍄", "🌙",
  "⭐", "🔥", "🌈", "❄️", "⚡", "🌊", "🍎", "🍋",
  "🍉", "🍇", "🍓", "🥕", "🌽", "🍞", "🧀", "🍕",
  "⚽", "🏀", "🎲", "🎸", "🎺", "🚀", "🚲", "⛵",
  "🏠", "🔑", "🔔", "💡", "📚", "✏️", "🎁", "⏰",
];

const HKDF_SALT_LABEL = "rcord-e2ee-v1";
const HKDF_INFO_LABEL = "rcord secret dm v1:";
const BASE64URL = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });

function subtle(): SubtleCrypto {
  return globalThis.crypto.subtle;
}

function owned(view: Uint8Array): Uint8Array<ArrayBuffer> {
  const copy = new Uint8Array(view.length);
  copy.set(view);
  return copy;
}

function utf8(text: string): Uint8Array<ArrayBuffer> {
  return owned(encoder.encode(text));
}

function concat(...parts: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const joined = new Uint8Array(parts.reduce((total, part) => total + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    joined.set(part, offset);
    offset += part.length;
  }
  return joined;
}

export function encodeBase64url(bytes: Uint8Array): string {
  let encoded = "";
  for (let index = 0; index < bytes.length; index += 3) {
    const chunk = bytes.subarray(index, index + 3);
    let buffer = 0;
    for (let offset = 0; offset < chunk.length; offset += 1) {
      buffer |= chunk[offset] << (16 - 8 * offset);
    }
    for (let sextet = 0; sextet <= chunk.length; sextet += 1) {
      encoded += BASE64URL[(buffer >> (18 - 6 * sextet)) & 0x3f];
    }
  }
  return encoded;
}

export function decodeBase64url(text: string): Uint8Array<ArrayBuffer> | null {
  if (text.length % 4 === 1) {
    return null;
  }
  const bytes: number[] = [];
  for (let index = 0; index < text.length; index += 4) {
    const chunk = text.slice(index, index + 4);
    let buffer = 0;
    for (let offset = 0; offset < chunk.length; offset += 1) {
      const value = BASE64URL.indexOf(chunk[offset]);
      if (value < 0) {
        return null;
      }
      buffer |= value << (18 - 6 * offset);
    }
    const produced = chunk.length - 1;
    const mask = produced === 1 ? 0xffff : produced === 2 ? 0xff : 0;
    if ((buffer & mask) !== 0) {
      return null;
    }
    for (let byte = 0; byte < produced; byte += 1) {
      bytes.push((buffer >> (16 - 8 * byte)) & 0xff);
    }
  }
  return Uint8Array.from(bytes);
}

function hex(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function publicJwkOf(jwk: JsonWebKey): PublicJwk | null {
  if (jwk.kty !== "EC" || jwk.crv !== CURVE || typeof jwk.x !== "string" || typeof jwk.y !== "string") {
    return null;
  }
  if (decodeBase64url(jwk.x)?.length !== 32 || decodeBase64url(jwk.y)?.length !== 32) {
    return null;
  }
  return { kty: "EC", crv: CURVE, x: jwk.x, y: jwk.y };
}

export function rawPoint(jwk: PublicJwk): Uint8Array<ArrayBuffer> {
  const x = decodeBase64url(jwk.x);
  const y = decodeBase64url(jwk.y);
  if (x === null || y === null || x.length !== 32 || y.length !== 32) {
    throw new Error("invalid P-256 public key");
  }
  return concat(Uint8Array.of(4), x, y);
}

export async function keyIdOf(jwk: PublicJwk): Promise<string> {
  const digest = new Uint8Array(await subtle().digest("SHA-256", rawPoint(jwk)));
  return hex(digest.subarray(0, KEY_ID_CHARS / 2));
}

export async function generateIdentity(): Promise<Identity> {
  const pair = await subtle().generateKey({ name: "ECDH", namedCurve: CURVE }, true, ["deriveBits"]);
  const exported = publicJwkOf(await subtle().exportKey("jwk", pair.publicKey));
  if (exported === null) {
    throw new Error("the browser exported an unexpected public key");
  }
  return { privateKey: pair.privateKey, publicJwk: exported, keyId: await keyIdOf(exported) };
}

export async function importPublicKey(jwk: PublicJwk): Promise<CryptoKey> {
  return subtle().importKey("jwk", { ...jwk, ext: true }, { name: "ECDH", namedCurve: CURVE }, true, []);
}

export async function importPrivateKey(jwk: PrivateJwk): Promise<CryptoKey> {
  return subtle().importKey(
    "jwk",
    { kty: "EC", crv: CURVE, x: jwk.x, y: jwk.y, d: jwk.d, ext: true },
    { name: "ECDH", namedCurve: CURVE },
    true,
    ["deriveBits"],
  );
}

function compareBytes(left: Uint8Array, right: Uint8Array): number {
  const length = Math.min(left.length, right.length);
  for (let index = 0; index < length; index += 1) {
    if (left[index] !== right[index]) {
      return left[index] - right[index];
    }
  }
  return left.length - right.length;
}

function sortedPoints(own: PublicJwk, peer: PublicJwk): Uint8Array<ArrayBuffer> {
  const points = [rawPoint(own), rawPoint(peer)].sort(compareBytes);
  return concat(points[0], points[1]);
}

export async function deriveConversationKey(
  privateKey: CryptoKey,
  ownJwk: PublicJwk,
  peerJwk: PublicJwk,
  dmId: string,
): Promise<CryptoKey> {
  const peer = await importPublicKey(peerJwk);
  const shared = await subtle().deriveBits({ name: "ECDH", public: peer }, privateKey, 256);
  const material = await subtle().importKey("raw", shared, "HKDF", false, ["deriveKey"]);
  const salt = new Uint8Array(
    await subtle().digest("SHA-256", concat(utf8(HKDF_SALT_LABEL), sortedPoints(ownJwk, peerJwk))),
  );
  return subtle().deriveKey(
    { name: "HKDF", hash: "SHA-256", salt, info: utf8(`${HKDF_INFO_LABEL}${dmId}`) },
    material,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"],
  );
}

export function associatedData(dmId: string, authorId: string, senderKeyId: string): Uint8Array<ArrayBuffer> {
  return utf8(`${dmId}:${authorId}:${senderKeyId}`);
}

export async function sealText(
  key: CryptoKey,
  plaintext: string,
  aad: Uint8Array<ArrayBuffer>,
  senderKeyId: string,
): Promise<SealedPayload> {
  if (Array.from(plaintext).length > PLAINTEXT_MAX_CHARS) {
    throw new Error("message too long");
  }
  const nonce = globalThis.crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
  const sealed = await subtle().encrypt({ name: "AES-GCM", iv: nonce, additionalData: aad }, key, utf8(plaintext));
  return { ciphertext: encodeBase64url(new Uint8Array(sealed)), nonce: encodeBase64url(nonce), sender_key_id: senderKeyId };
}

export async function openText(
  key: CryptoKey,
  payload: SealedPayload,
  aad: Uint8Array<ArrayBuffer>,
): Promise<string> {
  const nonce = decodeBase64url(payload.nonce);
  const sealed = decodeBase64url(payload.ciphertext);
  if (nonce === null || nonce.length !== NONCE_BYTES || sealed === null) {
    throw new Error("malformed encrypted payload");
  }
  const opened = await subtle().decrypt({ name: "AES-GCM", iv: nonce, additionalData: aad }, key, sealed);
  return decoder.decode(opened);
}

async function iteratedFingerprint(raw: Uint8Array, userId: string, iterations: number): Promise<Uint8Array> {
  let digest: Uint8Array = concat(Uint8Array.of(0, 0), raw, utf8(userId));
  for (let round = 0; round < iterations; round += 1) {
    digest = new Uint8Array(await subtle().digest("SHA-512", concat(digest, raw)));
  }
  return digest;
}

function fiveDigitChunks(bytes: Uint8Array): string[] {
  const chunks: string[] = [];
  for (let offset = 0; offset < 30; offset += 5) {
    let value = 0n;
    for (let index = 0; index < 5; index += 1) {
      value = (value << 8n) | BigInt(bytes[offset + index]);
    }
    chunks.push((value % 100000n).toString().padStart(5, "0"));
  }
  return chunks;
}

function emojiGrid(digest: Uint8Array): string[] {
  const grid: string[] = [];
  let buffer = 0;
  let bits = 0;
  let offset = 0;
  while (grid.length < 16) {
    if (bits < 6) {
      buffer = ((buffer << 8) | digest[offset]) & 0xffff;
      offset += 1;
      bits += 8;
    }
    bits -= 6;
    grid.push(SAFETY_EMOJIS[(buffer >> bits) & 0x3f]);
  }
  return grid;
}

function compareUserIds(left: string, right: string): number {
  const a = BigInt(left);
  const b = BigInt(right);
  return a < b ? -1 : a > b ? 1 : 0;
}

export async function safetyCode(
  userA: string,
  jwkA: PublicJwk,
  userB: string,
  jwkB: PublicJwk,
  iterations = SAFETY_ITERATIONS,
): Promise<SafetyCode> {
  const parties = [
    { user: userA, raw: rawPoint(jwkA) },
    { user: userB, raw: rawPoint(jwkB) },
  ].sort((left, right) => compareUserIds(left.user, right.user));
  const groups: string[] = [];
  for (const party of parties) {
    groups.push(...fiveDigitChunks(await iteratedFingerprint(party.raw, party.user, iterations)));
  }
  const gridDigest = new Uint8Array(
    await subtle().digest("SHA-256", concat(utf8("rcord-safety-grid"), sortedPoints(jwkA, jwkB))),
  );
  return { digits: groups.join(""), groups, emojis: emojiGrid(gridDigest) };
}

async function passphraseKey(passphrase: string, salt: Uint8Array<ArrayBuffer>, iterations: number): Promise<CryptoKey> {
  const material = await subtle().importKey("raw", utf8(passphrase.normalize("NFKC")), "PBKDF2", false, ["deriveKey"]);
  return subtle().deriveKey(
    { name: "PBKDF2", hash: "SHA-256", salt, iterations },
    material,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"],
  );
}

export function passphraseIssue(passphrase: string): string | null {
  return Array.from(passphrase.normalize("NFKC")).length < RECOVERY_MIN_PASSPHRASE
    ? `La phrase de passe doit compter au moins ${RECOVERY_MIN_PASSPHRASE} caractères.`
    : null;
}

export async function exportRecovery(
  identity: Identity,
  passphrase: string,
  iterations = RECOVERY_ITERATIONS,
): Promise<RecoveryFile> {
  const issue = passphraseIssue(passphrase);
  if (issue !== null) {
    throw new Error(issue);
  }
  const jwk = await subtle().exportKey("jwk", identity.privateKey);
  if (typeof jwk.d !== "string") {
    throw new Error("the private key cannot be exported");
  }
  const secret: PrivateJwk = { ...identity.publicJwk, d: jwk.d };
  const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
  const nonce = globalThis.crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
  const key = await passphraseKey(passphrase, salt, iterations);
  const sealed = await subtle().encrypt(
    { name: "AES-GCM", iv: nonce, additionalData: utf8(identity.keyId) },
    key,
    utf8(JSON.stringify(secret)),
  );
  return {
    v: 1,
    kind: "rcord-e2ee-recovery",
    kdf: "PBKDF2-SHA256",
    iterations,
    key_id: identity.keyId,
    salt: encodeBase64url(salt),
    nonce: encodeBase64url(nonce),
    ciphertext: encodeBase64url(new Uint8Array(sealed)),
  };
}

export function readRecoveryFile(text: string): RecoveryFile | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null) {
    return null;
  }
  const file = parsed as Record<string, unknown>;
  const iterations = file.iterations;
  if (
    file.v !== 1 ||
    file.kind !== "rcord-e2ee-recovery" ||
    file.kdf !== "PBKDF2-SHA256" ||
    typeof iterations !== "number" ||
    !Number.isInteger(iterations) ||
    iterations < 1 ||
    iterations > 10_000_000 ||
    typeof file.key_id !== "string" ||
    typeof file.salt !== "string" ||
    typeof file.nonce !== "string" ||
    typeof file.ciphertext !== "string"
  ) {
    return null;
  }
  return {
    v: 1,
    kind: "rcord-e2ee-recovery",
    kdf: "PBKDF2-SHA256",
    iterations,
    key_id: file.key_id,
    salt: file.salt,
    nonce: file.nonce,
    ciphertext: file.ciphertext,
  };
}

export async function importRecovery(file: RecoveryFile, passphrase: string): Promise<Identity> {
  const salt = decodeBase64url(file.salt);
  const nonce = decodeBase64url(file.nonce);
  const sealed = decodeBase64url(file.ciphertext);
  if (salt === null || nonce === null || sealed === null) {
    throw new Error("Fichier de récupération illisible.");
  }
  const key = await passphraseKey(passphrase, salt, file.iterations);
  let opened: ArrayBuffer;
  try {
    opened = await subtle().decrypt({ name: "AES-GCM", iv: nonce, additionalData: utf8(file.key_id) }, key, sealed);
  } catch {
    throw new Error("Phrase de passe incorrecte ou fichier altéré.");
  }
  const secret = JSON.parse(decoder.decode(opened)) as Partial<PrivateJwk>;
  const publicJwk = publicJwkOf(secret as JsonWebKey);
  if (publicJwk === null || typeof secret.d !== "string") {
    throw new Error("Fichier de récupération illisible.");
  }
  const keyId = await keyIdOf(publicJwk);
  if (keyId !== file.key_id) {
    throw new Error("Fichier de récupération incohérent.");
  }
  return { privateKey: await importPrivateKey({ ...publicJwk, d: secret.d }), publicJwk, keyId };
}

export function sameJwk(left: PublicJwk | null, right: PublicJwk | null): boolean {
  return left !== null && right !== null && left.x === right.x && left.y === right.y;
}
