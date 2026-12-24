export type PublicJwk = { kty: "EC"; crv: "P-256"; x: string; y: string };

export type PrivateJwk = PublicJwk & { d: string };

export type SealedPayload = { ciphertext: string; nonce: string; sender_key_id: string };

export type Identity = { privateKey: CryptoKey; publicJwk: PublicJwk; keyId: string };

export type SafetyCode = { digits: string; groups: string[]; emojis: string[] };

export type SecretFile = {
  id: string;
  key: string;
  iv: string;
  name: string;
  type: string;
  size: number;
  digest: string;
  spoiler?: boolean;
  format?: 2;
  fid?: string;
  chunk?: number;
};

export type SecretEnvelope = { v: 2; text: string; files: SecretFile[] };

export type SealedFile = { bytes: Uint8Array<ArrayBuffer>; meta: Omit<SecretFile, "id"> };

export type BackupPeer = { peer: string; keyId: string; publicJwk: PublicJwk; seenAt: number };

export type BackupTrust = {
  peer: string;
  keyId: string;
  verified: boolean;
  decidedAt: number;
  signingKeyId?: string | null;
  devices?: string[];
};

export type IdentitySecrets = { dh: PrivateJwk; sig: PrivateJwk | null };

export type SigningIdentity = { privateKey: CryptoKey; publicJwk: PublicJwk; keyId: string };

export type Keyring = {
  userId: string;
  secrets: IdentitySecrets;
  peers: BackupPeer[];
  trust: BackupTrust[];
  createdAt: number;
};

export type RestoredKeyring = Keyring & { identity: Identity; signing: SigningIdentity | null };

export type BackupFile = {
  v: 2 | 3;
  kind: "rcord-e2ee-backup";
  kdf: "PBKDF2-SHA256";
  iterations: number;
  user_id: string;
  key_id: string;
  signing_key_id: string | null;
  created_at: number;
  salt: string;
  nonce: string;
  ciphertext: string;
};

export type WrappedIdentity = {
  v: 3;
  kind: "rcord-e2ee-identity";
  kdf: "PBKDF2-SHA256";
  iterations: number;
  user_id: string;
  key_id: string;
  signing_key_id: string | null;
  salt: string;
  nonce: string;
  ciphertext: string;
};

export type DhPair = { privateKey: CryptoKey; publicJwk: PublicJwk; raw: Uint8Array<ArrayBuffer> };

export type DeviceRecord = { id: string; key: PublicJwk; added_at: number };

export type DeviceList = {
  v: 3;
  kind: "rcord-e2ee-devices";
  user_id: string;
  version: number;
  issued_at: number;
  identity_key_id: string;
  signing_key_id: string;
  devices: DeviceRecord[];
};

export type SignedDeviceList = { payload: string; signature: string };

export type SignedPrekey = { id: number; public_key_jwk: PublicJwk; signature: string };

export type OneTimePrekey = { id: number; public_key_jwk: PublicJwk };

export type PrekeyBundle = {
  device_id: string;
  device_key: PublicJwk;
  signed_prekey: SignedPrekey;
  one_time_prekey: OneTimePrekey | null;
};

export type VerifiedBundle = {
  userId: string;
  deviceId: string;
  deviceRaw: Uint8Array<ArrayBuffer>;
  spkId: number;
  spkRaw: Uint8Array<ArrayBuffer>;
  opkId: number;
  opkRaw: Uint8Array<ArrayBuffer> | null;
};

export type PendingPrekey = { ek: Uint8Array<ArrayBuffer>; spkId: number; opkId: number };

export type RatchetHeader = {
  sender: string;
  recipient: string;
  dh: Uint8Array<ArrayBuffer>;
  pn: number;
  n: number;
  prekey: PendingPrekey | null;
};

export type SkippedKey = { dh: string; n: number; mk: Uint8Array<ArrayBuffer> };

export type RatchetSession = {
  ad: Uint8Array<ArrayBuffer>;
  rootKey: Uint8Array<ArrayBuffer>;
  sending: DhPair;
  receiving: Uint8Array<ArrayBuffer> | null;
  sendChain: Uint8Array<ArrayBuffer> | null;
  receiveChain: Uint8Array<ArrayBuffer> | null;
  sent: number;
  received: number;
  previous: number;
  skipped: SkippedKey[];
  baseKey: string;
  pending: PendingPrekey | null;
  createdAt: number;
};

export type KeySource = () => Promise<DhPair>;

export type ContentV3 = { v: 3; text: string; files: SecretFile[]; id: string; sent_at: number };

export type DeviceKeyEntry = { device_id: string; header: string; key: string };

export type SealedV3 = {
  v: 3;
  ciphertext: string;
  nonce: string;
  sender_key_id: string;
  sender_device_id: string;
  keys: DeviceKeyEntry[];
};

export type SealedContent = {
  ciphertext: Uint8Array<ArrayBuffer>;
  nonce: Uint8Array<ArrayBuffer>;
  key: Uint8Array<ArrayBuffer>;
  digest: Uint8Array<ArrayBuffer>;
};

export type SafetyParty = { user: string; dh: PublicJwk; sig: PublicJwk | null };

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
export const BACKUP_ITERATIONS = 600_000;
export const LEGACY_RECOVERY_ITERATIONS = 310_000;
export const RECOVERY_MIN_PASSPHRASE = 10;
export const PLAINTEXT_MAX_CHARS = 4000;
export const SECRET_FILES_MAX = 10;
export const SECRET_NAME_MAX_CHARS = 120;
export const SECRET_TYPE_MAX_CHARS = 100;
export const SECRET_FILE_KEY_BYTES = 32;
export const SECRET_FILE_TAG_BYTES = 16;
export const BACKUP_PEERS_MAX = 2_000;
export const DEVICES_MAX = 5;
export const DEVICE_LIST_MAX_BYTES = 6_144;
export const DEVICE_KEYS_MAX = 2 * DEVICES_MAX;
export const PREKEYS_TARGET = 30;
export const PREKEYS_LOW = 10;
export const PREKEY_ID_MAX = 2_147_483_647;
export const RANDOM_PREKEY_IDS = 1_073_741_824;
export const SPK_ROTATION_MS = 7 * 24 * 3_600_000;
export const SPK_GRACE_MS = 14 * 24 * 3_600_000;
export const MAX_SKIP = 1_000;
export const MAX_SKIPPED_TOTAL = 5_000;
export const SESSIONS_KEPT = 5;
export const HEADER_BYTES = 91;
export const PREKEY_HEADER_BYTES = 164;
export const WRAPPED_KEY_BYTES = 48;
export const CONTENT_KEY_BYTES = 32;
export const SIGNATURE_BYTES = 64;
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
const FILE_AAD_LABEL = "rcord-e2ee-file-v1:";
const BACKUP_AAD_LABEL = "rcord-e2ee-backup-v2:";
const HEX_KEY_ID = /^[0-9a-f]{16}$/;
const SNOWFLAKE = /^[0-9]{1,20}$/;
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

export async function generateIdentity(extractable: boolean): Promise<Identity> {
  const pair = await subtle().generateKey({ name: "ECDH", namedCurve: CURVE }, extractable, ["deriveBits"]);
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
    { kty: "EC", crv: CURVE, x: jwk.x, y: jwk.y, d: jwk.d },
    { name: "ECDH", namedCurve: CURVE },
    false,
    ["deriveBits"],
  );
}

export function privateJwkOf(value: unknown): PrivateJwk | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  const publicJwk = publicJwkOf(raw as JsonWebKey);
  if (publicJwk === null || typeof raw.d !== "string" || decodeBase64url(raw.d)?.length !== 32) {
    return null;
  }
  return { ...publicJwk, d: raw.d };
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

export function envelopeData(dmId: string, authorId: string, senderKeyId: string): Uint8Array<ArrayBuffer> {
  return utf8(`${dmId}:${authorId}:${senderKeyId}:v2`);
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

export function fieldText(value: unknown, max: number): string | null {
  return typeof value === "string" && Array.from(value).length <= max ? value : null;
}

function decodedLength(value: unknown, bytes: number): string | null {
  return typeof value === "string" && decodeBase64url(value)?.length === bytes ? value : null;
}

function readSecretFile(value: unknown): SecretFile | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  const id = typeof raw.id === "string" && SNOWFLAKE.test(raw.id) ? raw.id : null;
  const key = decodedLength(raw.key, SECRET_FILE_KEY_BYTES);
  const iv = decodedLength(raw.iv, NONCE_BYTES);
  const digest = decodedLength(raw.digest, 32);
  const name = fieldText(raw.name, SECRET_NAME_MAX_CHARS);
  const type = fieldText(raw.type, SECRET_TYPE_MAX_CHARS);
  const size = raw.size;
  const chunked = raw.format === 2;
  const fid = chunked ? decodedLength(raw.fid, 16) : null;
  const chunk = raw.chunk;
  if (
    chunked &&
    (fid === null || typeof chunk !== "number" || !Number.isInteger(chunk) || chunk < 65_536 || chunk > 4_194_304)
  ) {
    return null;
  }
  if (
    id === null ||
    key === null ||
    iv === null ||
    digest === null ||
    name === null ||
    type === null ||
    typeof size !== "number" ||
    !Number.isInteger(size) ||
    size < 0 ||
    size > 2 ** 40
  ) {
    return null;
  }
  const file: SecretFile = { id, key, iv, name, type, size, digest, spoiler: raw.spoiler === true };
  return chunked && fid !== null && typeof chunk === "number" ? { ...file, format: 2, fid, chunk } : file;
}

export function readEnvelope(text: string): SecretEnvelope | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null) {
    return null;
  }
  const raw = parsed as Record<string, unknown>;
  const body = fieldText(raw.text, PLAINTEXT_MAX_CHARS);
  if (raw.v !== 2 || body === null || !Array.isArray(raw.files) || raw.files.length > SECRET_FILES_MAX) {
    return null;
  }
  const files: SecretFile[] = [];
  for (const entry of raw.files) {
    const file = readSecretFile(entry);
    if (file === null || files.some((known) => known.id === file.id)) {
      return null;
    }
    files.push(file);
  }
  return { v: 2, text: body, files };
}

export async function sealEnvelope(
  key: CryptoKey,
  envelope: SecretEnvelope,
  aad: Uint8Array<ArrayBuffer>,
  senderKeyId: string,
): Promise<SealedPayload> {
  if (Array.from(envelope.text).length > PLAINTEXT_MAX_CHARS || envelope.files.length > SECRET_FILES_MAX) {
    throw new Error("message too long");
  }
  const nonce = globalThis.crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
  const sealed = await subtle().encrypt(
    { name: "AES-GCM", iv: nonce, additionalData: aad },
    key,
    utf8(JSON.stringify(envelope)),
  );
  return { ciphertext: encodeBase64url(new Uint8Array(sealed)), nonce: encodeBase64url(nonce), sender_key_id: senderKeyId };
}

export function safeFileName(raw: string): string {
  const last = raw.split(/[\\/]/).pop() ?? "";
  const cleaned = Array.from(last.replace(/[\u0000-\u001f\u007f]/g, "").trim()).slice(0, SECRET_NAME_MAX_CHARS).join("");
  return cleaned === "" ? "fichier" : cleaned;
}

function fileData(dmId: string): Uint8Array<ArrayBuffer> {
  return utf8(`${FILE_AAD_LABEL}${dmId}`);
}

export async function sealFile(plain: ArrayBuffer, dmId: string, name: string, type: string): Promise<SealedFile> {
  const raw = globalThis.crypto.getRandomValues(new Uint8Array(SECRET_FILE_KEY_BYTES));
  const iv = globalThis.crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
  const key = await subtle().importKey("raw", raw, { name: "AES-GCM" }, false, ["encrypt"]);
  const sealed = new Uint8Array(
    await subtle().encrypt({ name: "AES-GCM", iv, additionalData: fileData(dmId) }, key, plain),
  );
  const digest = new Uint8Array(await subtle().digest("SHA-256", sealed));
  return {
    bytes: sealed,
    meta: {
      key: encodeBase64url(raw),
      iv: encodeBase64url(iv),
      name: safeFileName(name),
      type: Array.from(type).slice(0, SECRET_TYPE_MAX_CHARS).join(""),
      size: plain.byteLength,
      digest: encodeBase64url(digest),
    },
  };
}

function sameBytes(left: Uint8Array, right: Uint8Array): boolean {
  if (left.length !== right.length) {
    return false;
  }
  let difference = 0;
  for (let index = 0; index < left.length; index += 1) {
    difference |= left[index] ^ right[index];
  }
  return difference === 0;
}

export async function openFile(sealed: ArrayBuffer, file: SecretFile, dmId: string): Promise<Uint8Array<ArrayBuffer>> {
  const bytes = new Uint8Array(sealed);
  const expected = decodeBase64url(file.digest);
  const raw = decodeBase64url(file.key);
  const iv = decodeBase64url(file.iv);
  if (expected === null || raw === null || iv === null || bytes.length !== file.size + SECRET_FILE_TAG_BYTES) {
    throw new Error("Fichier chiffré altéré ou incomplet.");
  }
  const digest = new Uint8Array(await subtle().digest("SHA-256", bytes));
  if (!sameBytes(digest, expected)) {
    throw new Error("Fichier chiffré altéré ou incomplet.");
  }
  const key = await subtle().importKey("raw", raw, { name: "AES-GCM" }, false, ["decrypt"]);
  try {
    return new Uint8Array(await subtle().decrypt({ name: "AES-GCM", iv, additionalData: fileData(dmId) }, key, bytes));
  } catch {
    throw new Error("Fichier chiffré altéré ou incomplet.");
  }
}

function startsWith(bytes: Uint8Array, prefix: readonly number[], at = 0): boolean {
  return prefix.every((value, index) => bytes[at + index] === value);
}

export function inlineMedia(bytes: Uint8Array): string | null {
  if (startsWith(bytes, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) {
    return "image/png";
  }
  if (startsWith(bytes, [0xff, 0xd8, 0xff])) {
    return "image/jpeg";
  }
  if (startsWith(bytes, [0x47, 0x49, 0x46, 0x38])) {
    return "image/gif";
  }
  if (startsWith(bytes, [0x52, 0x49, 0x46, 0x46]) && startsWith(bytes, [0x57, 0x45, 0x42, 0x50], 8)) {
    return "image/webp";
  }
  if (startsWith(bytes, [0x52, 0x49, 0x46, 0x46]) && startsWith(bytes, [0x57, 0x41, 0x56, 0x45], 8)) {
    return "audio/wav";
  }
  if (startsWith(bytes, [0x4f, 0x67, 0x67, 0x53])) {
    return "audio/ogg";
  }
  if (startsWith(bytes, [0x1a, 0x45, 0xdf, 0xa3])) {
    return "video/webm";
  }
  if (startsWith(bytes, [0x66, 0x74, 0x79, 0x70], 4)) {
    return "video/mp4";
  }
  if (startsWith(bytes, [0x49, 0x44, 0x33]) || startsWith(bytes, [0xff, 0xfb])) {
    return "audio/mpeg";
  }
  return null;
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
    iterations < LEGACY_RECOVERY_ITERATIONS ||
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

export async function importRecovery(
  file: RecoveryFile,
  passphrase: string,
): Promise<Identity & { secrets: IdentitySecrets }> {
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
  const dh = { ...publicJwk, d: secret.d };
  return { privateKey: await importPrivateKey(dh), publicJwk, keyId, secrets: { dh, sig: null } };
}

function hexOf(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

async function checksum(value: unknown): Promise<string> {
  return hexOf(new Uint8Array(await subtle().digest("SHA-256", utf8(JSON.stringify(value)))));
}

function backupData(
  version: 2 | 3,
  userId: string,
  keyId: string,
  signingKeyId: string | null,
  iterations: number,
): Uint8Array<ArrayBuffer> {
  return version === 2
    ? utf8(`${BACKUP_AAD_LABEL}${userId}:${keyId}:${iterations}`)
    : utf8(`rcord-e2ee-backup-v3:${userId}:${keyId}:${signingKeyId ?? ""}:${iterations}`);
}

async function secretIds(secrets: IdentitySecrets): Promise<{ dh: PublicJwk; keyId: string; signingKeyId: string | null }> {
  const dh = publicJwkOf(secrets.dh);
  const sig = secrets.sig === null ? null : publicJwkOf(secrets.sig);
  if (dh === null || (secrets.sig !== null && sig === null)) {
    throw new Error("Clé d'identité illisible.");
  }
  return { dh, keyId: await keyIdOf(dh), signingKeyId: sig === null ? null : await keyIdOf(sig) };
}

function canonicalSecret(jwk: PrivateJwk): PrivateJwk {
  return { kty: "EC", crv: CURVE, x: jwk.x, y: jwk.y, d: jwk.d };
}

export async function exportKeyring(
  keyring: Keyring,
  passphrase: string,
  iterations = BACKUP_ITERATIONS,
): Promise<BackupFile> {
  const issue = passphraseIssue(passphrase);
  if (issue !== null) {
    throw new Error(issue);
  }
  if (!Number.isInteger(iterations) || iterations < BACKUP_ITERATIONS) {
    throw new Error("La sauvegarde exige au moins 600 000 itérations.");
  }
  const ids = await secretIds(keyring.secrets);
  const content = {
    identity: canonicalSecret(keyring.secrets.dh),
    signing: keyring.secrets.sig === null ? null : canonicalSecret(keyring.secrets.sig),
    peers: keyring.peers.slice(0, BACKUP_PEERS_MAX),
    trust: keyring.trust.slice(0, BACKUP_PEERS_MAX),
  };
  const payload = {
    v: 3,
    user_id: keyring.userId,
    key_id: ids.keyId,
    signing_key_id: ids.signingKeyId,
    created_at: keyring.createdAt,
    checksum: await checksum(content),
    ...content,
  };
  const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
  const nonce = globalThis.crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
  const key = await passphraseKey(passphrase, salt, iterations);
  const sealed = await subtle().encrypt(
    { name: "AES-GCM", iv: nonce, additionalData: backupData(3, keyring.userId, ids.keyId, ids.signingKeyId, iterations) },
    key,
    utf8(JSON.stringify(payload)),
  );
  return {
    v: 3,
    kind: "rcord-e2ee-backup",
    kdf: "PBKDF2-SHA256",
    iterations,
    user_id: keyring.userId,
    key_id: ids.keyId,
    signing_key_id: ids.signingKeyId,
    created_at: keyring.createdAt,
    salt: encodeBase64url(salt),
    nonce: encodeBase64url(nonce),
    ciphertext: encodeBase64url(new Uint8Array(sealed)),
  };
}

export function readBackupFile(text: string): BackupFile | RecoveryFile | null {
  const recovery = readRecoveryFile(text);
  if (recovery !== null) {
    return recovery;
  }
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
  const version = file.v;
  const signingKeyId = version === 3 ? file.signing_key_id : null;
  if (
    (version !== 2 && version !== 3) ||
    file.kind !== "rcord-e2ee-backup" ||
    file.kdf !== "PBKDF2-SHA256" ||
    typeof iterations !== "number" ||
    !Number.isInteger(iterations) ||
    iterations < BACKUP_ITERATIONS ||
    iterations > 10_000_000 ||
    typeof file.user_id !== "string" ||
    !SNOWFLAKE.test(file.user_id) ||
    typeof file.key_id !== "string" ||
    !HEX_KEY_ID.test(file.key_id) ||
    (signingKeyId !== null && (typeof signingKeyId !== "string" || !HEX_KEY_ID.test(signingKeyId))) ||
    typeof file.created_at !== "number" ||
    typeof file.salt !== "string" ||
    typeof file.nonce !== "string" ||
    typeof file.ciphertext !== "string"
  ) {
    return null;
  }
  return {
    v: version,
    kind: "rcord-e2ee-backup",
    kdf: "PBKDF2-SHA256",
    iterations,
    user_id: file.user_id,
    key_id: file.key_id,
    signing_key_id: signingKeyId as string | null,
    created_at: file.created_at,
    salt: file.salt,
    nonce: file.nonce,
    ciphertext: file.ciphertext,
  };
}

function readPeers(value: unknown): BackupPeer[] | null {
  if (!Array.isArray(value) || value.length > BACKUP_PEERS_MAX) {
    return null;
  }
  const peers: BackupPeer[] = [];
  for (const entry of value) {
    if (typeof entry !== "object" || entry === null) {
      return null;
    }
    const raw = entry as Record<string, unknown>;
    const publicJwk = publicJwkOf((raw.publicJwk ?? {}) as JsonWebKey);
    if (
      typeof raw.peer !== "string" ||
      !SNOWFLAKE.test(raw.peer) ||
      typeof raw.keyId !== "string" ||
      !HEX_KEY_ID.test(raw.keyId) ||
      publicJwk === null ||
      typeof raw.seenAt !== "number"
    ) {
      return null;
    }
    peers.push({ peer: raw.peer, keyId: raw.keyId, publicJwk, seenAt: raw.seenAt });
  }
  return peers;
}

function readDeviceIds(value: unknown): string[] | null {
  if (value === undefined) {
    return [];
  }
  if (!Array.isArray(value) || value.length > BACKUP_PEERS_MAX) {
    return null;
  }
  return value.every((entry) => typeof entry === "string" && HEX_KEY_ID.test(entry)) ? (value as string[]) : null;
}

function readTrust(value: unknown): BackupTrust[] | null {
  if (!Array.isArray(value) || value.length > BACKUP_PEERS_MAX) {
    return null;
  }
  const trust: BackupTrust[] = [];
  for (const entry of value) {
    if (typeof entry !== "object" || entry === null) {
      return null;
    }
    const raw = entry as Record<string, unknown>;
    const signingKeyId = raw.signingKeyId ?? null;
    const devices = readDeviceIds(raw.devices);
    if (
      typeof raw.peer !== "string" ||
      !SNOWFLAKE.test(raw.peer) ||
      typeof raw.keyId !== "string" ||
      !HEX_KEY_ID.test(raw.keyId) ||
      typeof raw.verified !== "boolean" ||
      typeof raw.decidedAt !== "number" ||
      (signingKeyId !== null && (typeof signingKeyId !== "string" || !HEX_KEY_ID.test(signingKeyId))) ||
      devices === null
    ) {
      return null;
    }
    const decision: BackupTrust = { peer: raw.peer, keyId: raw.keyId, verified: raw.verified, decidedAt: raw.decidedAt };
    trust.push(
      raw.signingKeyId === undefined && raw.devices === undefined
        ? decision
        : { ...decision, signingKeyId: signingKeyId as string | null, devices },
    );
  }
  return trust;
}

export async function sealIdentity(secrets: IdentitySecrets): Promise<{ identity: Identity; signing: SigningIdentity | null }> {
  const ids = await secretIds(secrets);
  const identity = { privateKey: await importPrivateKey(secrets.dh), publicJwk: ids.dh, keyId: ids.keyId };
  if (secrets.sig === null || ids.signingKeyId === null) {
    return { identity, signing: null };
  }
  return { identity, signing: await importSigning(secrets.sig) };
}

export async function importKeyring(file: BackupFile, passphrase: string, expectedUser: string): Promise<RestoredKeyring> {
  if (file.user_id !== expectedUser) {
    throw new Error("Cette sauvegarde appartient à un autre compte.");
  }
  if (file.iterations < BACKUP_ITERATIONS) {
    throw new Error("Sauvegarde trop faible : moins de 600 000 itérations.");
  }
  const salt = decodeBase64url(file.salt);
  const nonce = decodeBase64url(file.nonce);
  const sealed = decodeBase64url(file.ciphertext);
  if (salt === null || nonce === null || sealed === null) {
    throw new Error("Sauvegarde illisible.");
  }
  const key = await passphraseKey(passphrase, salt, file.iterations);
  let opened: ArrayBuffer;
  try {
    opened = await subtle().decrypt(
      {
        name: "AES-GCM",
        iv: nonce,
        additionalData: backupData(file.v, file.user_id, file.key_id, file.signing_key_id, file.iterations),
      },
      key,
      sealed,
    );
  } catch {
    throw new Error("Phrase de passe incorrecte ou sauvegarde altérée.");
  }
  let payload: Record<string, unknown>;
  try {
    payload = JSON.parse(decoder.decode(opened)) as Record<string, unknown>;
  } catch {
    throw new Error("Sauvegarde illisible.");
  }
  const dh = privateJwkOf(payload.identity);
  const sig = file.v === 3 && payload.signing !== null ? privateJwkOf(payload.signing) : null;
  const peers = readPeers(payload.peers);
  const trust = readTrust(payload.trust);
  if (
    payload.v !== file.v ||
    payload.user_id !== file.user_id ||
    payload.key_id !== file.key_id ||
    dh === null ||
    (file.v === 3 && payload.signing !== null && sig === null) ||
    peers === null ||
    trust === null
  ) {
    throw new Error("Sauvegarde incohérente.");
  }
  const expectedChecksum =
    file.v === 2
      ? await checksum({ identity: payload.identity, peers: payload.peers, trust: payload.trust })
      : await checksum({ identity: payload.identity, signing: payload.signing, peers: payload.peers, trust: payload.trust });
  const secrets: IdentitySecrets = { dh, sig };
  const ids = await secretIds(secrets);
  if (payload.checksum !== expectedChecksum || ids.keyId !== file.key_id || ids.signingKeyId !== file.signing_key_id) {
    throw new Error("Sauvegarde incohérente.");
  }
  for (const peer of peers) {
    if ((await keyIdOf(peer.publicJwk)) !== peer.keyId) {
      throw new Error("Sauvegarde incohérente : une clé de correspondant ne correspond pas à son empreinte.");
    }
  }
  const sealedKeys = await sealIdentity(secrets);
  return {
    userId: file.user_id,
    secrets,
    peers,
    trust,
    createdAt: typeof payload.created_at === "number" ? payload.created_at : file.created_at,
    identity: sealedKeys.identity,
    signing: sealedKeys.signing,
  };
}

export function mergeTrust(local: BackupTrust | null, imported: BackupTrust): BackupTrust {
  if (local === null || imported.decidedAt > local.decidedAt) {
    return imported;
  }
  return local;
}

export function sameJwk(left: PublicJwk | null, right: PublicJwk | null): boolean {
  return left !== null && right !== null && left.x === right.x && left.y === right.y;
}

const ZERO_SALT = new Uint8Array(32);
const X3DH_PAD = new Uint8Array(32).fill(0xff);
const HEX_DEVICE = HEX_KEY_ID;
const CONTENT_ID = /^[A-Za-z0-9_-]{22}$/;

function bytesFromHex(text: string): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(text.length / 2);
  for (let index = 0; index < bytes.length; index += 1) {
    bytes[index] = Number.parseInt(text.slice(index * 2, index * 2 + 2), 16);
  }
  return bytes;
}

function u32(value: number): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value);
  return bytes;
}

function readU32(bytes: Uint8Array, at: number): number {
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(at);
}

async function sha256(data: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
  return new Uint8Array(await subtle().digest("SHA-256", data));
}

async function hkdfBytes(
  ikm: Uint8Array<ArrayBuffer>,
  salt: Uint8Array<ArrayBuffer>,
  info: string,
  length: number,
): Promise<Uint8Array<ArrayBuffer>> {
  const material = await subtle().importKey("raw", ikm, "HKDF", false, ["deriveBits"]);
  return new Uint8Array(
    await subtle().deriveBits({ name: "HKDF", hash: "SHA-256", salt, info: utf8(info) }, material, length * 8),
  );
}

async function hmacBytes(key: Uint8Array<ArrayBuffer>, data: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
  const material = await subtle().importKey("raw", key, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return new Uint8Array(await subtle().sign("HMAC", material, data));
}

async function agree(privateKey: CryptoKey, peerRaw: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
  const peer = await subtle().importKey("raw", peerRaw, { name: "ECDH", namedCurve: CURVE }, false, []);
  return new Uint8Array(await subtle().deriveBits({ name: "ECDH", public: peer }, privateKey, 256));
}

export function isPoint(raw: Uint8Array): boolean {
  return raw.length === 65 && raw[0] === 4;
}

export async function generateDhPair(extractable = false): Promise<DhPair> {
  const pair = await subtle().generateKey({ name: "ECDH", namedCurve: CURVE }, extractable, ["deriveBits"]);
  const publicJwk = publicJwkOf(await subtle().exportKey("jwk", pair.publicKey));
  if (publicJwk === null) {
    throw new Error("the browser exported an unexpected public key");
  }
  return { privateKey: pair.privateKey, publicJwk, raw: rawPoint(publicJwk) };
}

export async function importDhPair(jwk: PrivateJwk): Promise<DhPair> {
  const publicJwk: PublicJwk = { kty: "EC", crv: CURVE, x: jwk.x, y: jwk.y };
  return { privateKey: await importPrivateKey(jwk), publicJwk, raw: rawPoint(publicJwk) };
}

export async function generateSigning(extractable = false): Promise<SigningIdentity> {
  const pair = await subtle().generateKey({ name: "ECDSA", namedCurve: CURVE }, extractable, ["sign", "verify"]);
  const publicJwk = publicJwkOf(await subtle().exportKey("jwk", pair.publicKey));
  if (publicJwk === null) {
    throw new Error("the browser exported an unexpected public key");
  }
  return { privateKey: pair.privateKey, publicJwk, keyId: await keyIdOf(publicJwk) };
}

export async function importSigning(jwk: PrivateJwk): Promise<SigningIdentity> {
  const publicJwk: PublicJwk = { kty: "EC", crv: CURVE, x: jwk.x, y: jwk.y };
  const privateKey = await subtle().importKey(
    "jwk",
    { kty: "EC", crv: CURVE, x: jwk.x, y: jwk.y, d: jwk.d },
    { name: "ECDSA", namedCurve: CURVE },
    false,
    ["sign"],
  );
  return { privateKey, publicJwk, keyId: await keyIdOf(publicJwk) };
}

export async function signBytes(privateKey: CryptoKey, data: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
  return new Uint8Array(await subtle().sign({ name: "ECDSA", hash: "SHA-256" }, privateKey, data));
}

export async function verifyBytes(
  publicJwk: PublicJwk,
  data: Uint8Array<ArrayBuffer>,
  signature: Uint8Array<ArrayBuffer>,
): Promise<boolean> {
  if (signature.length !== SIGNATURE_BYTES) {
    return false;
  }
  try {
    const key = await subtle().importKey("jwk", { ...publicJwk, ext: true }, { name: "ECDSA", namedCurve: CURVE }, false, [
      "verify",
    ]);
    return await subtle().verify({ name: "ECDSA", hash: "SHA-256" }, key, signature, data);
  } catch {
    return false;
  }
}

async function exportedSecret(key: CryptoKey): Promise<PrivateJwk> {
  const secret = privateJwkOf(await subtle().exportKey("jwk", key));
  if (secret === null) {
    throw new Error("the private key cannot be exported");
  }
  return canonicalSecret(secret);
}

function identityData(userId: string, keyId: string, signingKeyId: string | null, iterations: number): Uint8Array<ArrayBuffer> {
  return utf8(`rcord-e2ee-identity-v3:${userId}:${keyId}:${signingKeyId ?? ""}:${iterations}`);
}

export async function wrapIdentity(
  userId: string,
  secrets: IdentitySecrets,
  passphrase: string,
  iterations = BACKUP_ITERATIONS,
): Promise<WrappedIdentity> {
  const issue = passphraseIssue(passphrase);
  if (issue !== null) {
    throw new Error(issue);
  }
  if (!Number.isInteger(iterations) || iterations < BACKUP_ITERATIONS) {
    throw new Error("La phrase de récupération exige au moins 600 000 itérations.");
  }
  const ids = await secretIds(secrets);
  const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
  const nonce = globalThis.crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
  const key = await passphraseKey(passphrase, salt, iterations);
  const body = {
    dh: canonicalSecret(secrets.dh),
    sig: secrets.sig === null ? null : canonicalSecret(secrets.sig),
  };
  const sealed = await subtle().encrypt(
    { name: "AES-GCM", iv: nonce, additionalData: identityData(userId, ids.keyId, ids.signingKeyId, iterations) },
    key,
    utf8(JSON.stringify(body)),
  );
  return {
    v: 3,
    kind: "rcord-e2ee-identity",
    kdf: "PBKDF2-SHA256",
    iterations,
    user_id: userId,
    key_id: ids.keyId,
    signing_key_id: ids.signingKeyId,
    salt: encodeBase64url(salt),
    nonce: encodeBase64url(nonce),
    ciphertext: encodeBase64url(new Uint8Array(sealed)),
  };
}

export function readWrappedIdentity(value: unknown): WrappedIdentity | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  const iterations = raw.iterations;
  const signingKeyId = raw.signing_key_id ?? null;
  if (
    raw.v !== 3 ||
    raw.kind !== "rcord-e2ee-identity" ||
    raw.kdf !== "PBKDF2-SHA256" ||
    typeof iterations !== "number" ||
    !Number.isInteger(iterations) ||
    iterations < BACKUP_ITERATIONS ||
    iterations > 10_000_000 ||
    typeof raw.user_id !== "string" ||
    !SNOWFLAKE.test(raw.user_id) ||
    typeof raw.key_id !== "string" ||
    !HEX_KEY_ID.test(raw.key_id) ||
    (signingKeyId !== null && (typeof signingKeyId !== "string" || !HEX_KEY_ID.test(signingKeyId))) ||
    typeof raw.salt !== "string" ||
    typeof raw.nonce !== "string" ||
    typeof raw.ciphertext !== "string"
  ) {
    return null;
  }
  return {
    v: 3,
    kind: "rcord-e2ee-identity",
    kdf: "PBKDF2-SHA256",
    iterations,
    user_id: raw.user_id,
    key_id: raw.key_id,
    signing_key_id: signingKeyId as string | null,
    salt: raw.salt,
    nonce: raw.nonce,
    ciphertext: raw.ciphertext,
  };
}

export async function unwrapIdentity(wrapped: WrappedIdentity, passphrase: string, userId: string): Promise<IdentitySecrets> {
  const checked = readWrappedIdentity(wrapped);
  if (checked === null || checked.user_id !== userId) {
    throw new Error("Identité protégée illisible ou trop faible (600 000 itérations au moins).");
  }
  const salt = decodeBase64url(checked.salt);
  const nonce = decodeBase64url(checked.nonce);
  const sealed = decodeBase64url(checked.ciphertext);
  if (salt === null || nonce === null || sealed === null) {
    throw new Error("Identité protégée illisible.");
  }
  const key = await passphraseKey(passphrase, salt, checked.iterations);
  let opened: ArrayBuffer;
  try {
    opened = await subtle().decrypt(
      {
        name: "AES-GCM",
        iv: nonce,
        additionalData: identityData(userId, checked.key_id, checked.signing_key_id, checked.iterations),
      },
      key,
      sealed,
    );
  } catch {
    throw new Error("Phrase de récupération incorrecte.");
  }
  let body: Record<string, unknown>;
  try {
    body = JSON.parse(decoder.decode(opened)) as Record<string, unknown>;
  } catch {
    throw new Error("Identité protégée illisible.");
  }
  const dh = privateJwkOf(body.dh);
  const sig = body.sig === null ? null : privateJwkOf(body.sig);
  if (dh === null || (body.sig !== null && sig === null)) {
    throw new Error("Identité protégée illisible.");
  }
  const secrets: IdentitySecrets = { dh, sig };
  const ids = await secretIds(secrets);
  if (ids.keyId !== checked.key_id || ids.signingKeyId !== checked.signing_key_id) {
    throw new Error("Identité protégée incohérente.");
  }
  return secrets;
}

export async function changeIdentityPassphrase(
  wrapped: WrappedIdentity,
  previous: string,
  next: string,
  userId: string,
): Promise<WrappedIdentity> {
  const issue = passphraseIssue(next);
  if (issue !== null) {
    throw new Error(issue);
  }
  return wrapIdentity(userId, await unwrapIdentity(wrapped, previous, userId), next);
}

export async function createIdentityKeys(
  userId: string,
  passphrase: string | null,
): Promise<{ identity: Identity; signing: SigningIdentity; wrapped: WrappedIdentity | null }> {
  if (passphrase === null) {
    const identity = await generateIdentity(false);
    return { identity, signing: await generateSigning(false), wrapped: null };
  }
  const issue = passphraseIssue(passphrase);
  if (issue !== null) {
    throw new Error(issue);
  }
  const dh = await generateIdentity(true);
  const sig = await generateSigning(true);
  const secrets: IdentitySecrets = { dh: await exportedSecret(dh.privateKey), sig: await exportedSecret(sig.privateKey) };
  const wrapped = await wrapIdentity(userId, secrets, passphrase);
  const sealed = await sealIdentity(secrets);
  if (sealed.signing === null) {
    throw new Error("Clé de signature illisible.");
  }
  return { identity: sealed.identity, signing: sealed.signing, wrapped };
}

export async function upgradeIdentity(
  userId: string,
  legacy: Identity,
  passphrase: string | null,
  dhSecret: PrivateJwk | null = null,
): Promise<{ identity: Identity; signing: SigningIdentity; wrapped: WrappedIdentity | null }> {
  if (passphrase !== null && passphraseIssue(passphrase) !== null) {
    throw new Error(passphraseIssue(passphrase) ?? "");
  }
  const dh = dhSecret ?? (legacy.privateKey.extractable ? await exportedSecret(legacy.privateKey) : null);
  if (passphrase === null) {
    const identity = dh === null ? legacy : (await sealIdentity({ dh, sig: null })).identity;
    return { identity, signing: await generateSigning(false), wrapped: null };
  }
  if (dh === null) {
    throw new Error("Cette clé n'est plus exportable : protégez-la en créant une nouvelle identité.");
  }
  const sig = await generateSigning(true);
  const secrets: IdentitySecrets = { dh, sig: await exportedSecret(sig.privateKey) };
  const wrapped = await wrapIdentity(userId, secrets, passphrase);
  const sealed = await sealIdentity(secrets);
  if (sealed.signing === null) {
    throw new Error("Clé de signature illisible.");
  }
  return { identity: sealed.identity, signing: sealed.signing, wrapped };
}

export function deviceListBytes(list: DeviceList): Uint8Array<ArrayBuffer> {
  return utf8(JSON.stringify(list));
}

export async function signDeviceList(list: DeviceList, signer: CryptoKey): Promise<SignedDeviceList> {
  const bytes = deviceListBytes(list);
  return { payload: encodeBase64url(bytes), signature: encodeBase64url(await signBytes(signer, bytes)) };
}

function readDeviceRecord(value: unknown): DeviceRecord | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  const key = publicJwkOf((raw.key ?? {}) as JsonWebKey);
  const addedAt = raw.added_at;
  if (
    typeof raw.id !== "string" ||
    !HEX_DEVICE.test(raw.id) ||
    key === null ||
    typeof addedAt !== "number" ||
    !Number.isInteger(addedAt) ||
    addedAt < 0
  ) {
    return null;
  }
  return { id: raw.id, key, added_at: addedAt };
}

export async function readDeviceList(
  signed: SignedDeviceList,
  signingJwk: PublicJwk,
  userId: string,
): Promise<DeviceList | null> {
  const bytes = decodeBase64url(signed.payload);
  const signature = decodeBase64url(signed.signature);
  if (bytes === null || signature === null || bytes.length > DEVICE_LIST_MAX_BYTES) {
    return null;
  }
  if (!(await verifyBytes(signingJwk, bytes, signature))) {
    return null;
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(decoder.decode(bytes));
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null) {
    return null;
  }
  const raw = parsed as Record<string, unknown>;
  const version = raw.version;
  const issuedAt = raw.issued_at;
  if (
    raw.v !== 3 ||
    raw.kind !== "rcord-e2ee-devices" ||
    raw.user_id !== userId ||
    typeof version !== "number" ||
    !Number.isInteger(version) ||
    version < 1 ||
    typeof issuedAt !== "number" ||
    !Number.isInteger(issuedAt) ||
    typeof raw.identity_key_id !== "string" ||
    !HEX_KEY_ID.test(raw.identity_key_id) ||
    raw.signing_key_id !== (await keyIdOf(signingJwk)) ||
    !Array.isArray(raw.devices) ||
    raw.devices.length < 1 ||
    raw.devices.length > DEVICES_MAX
  ) {
    return null;
  }
  const devices: DeviceRecord[] = [];
  for (const entry of raw.devices) {
    const device = readDeviceRecord(entry);
    if (device === null || devices.some((known) => known.id === device.id) || (await keyIdOf(device.key)) !== device.id) {
      return null;
    }
    devices.push(device);
  }
  return {
    v: 3,
    kind: "rcord-e2ee-devices",
    user_id: userId,
    version,
    issued_at: issuedAt,
    identity_key_id: raw.identity_key_id,
    signing_key_id: raw.signing_key_id as string,
    devices,
  };
}

export function prekeyStatement(userId: string, deviceId: string, prekeyId: number, publicJwk: PublicJwk): Uint8Array<ArrayBuffer> {
  return concat(utf8(`rcord-e2ee-spk-v3:${userId}:${deviceId}:${prekeyId}:`), rawPoint(publicJwk));
}

export async function signPrekey(
  signer: CryptoKey,
  userId: string,
  deviceId: string,
  prekeyId: number,
  publicJwk: PublicJwk,
): Promise<string> {
  return encodeBase64url(await signBytes(signer, prekeyStatement(userId, deviceId, prekeyId, publicJwk)));
}

function validPrekeyId(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= PREKEY_ID_MAX;
}

export function randomPrekeyIds(count: number, taken: Iterable<number>): number[] {
  const used = new Set([0, ...taken]);
  const ids: number[] = [];
  const draw = new Uint32Array(1);
  while (ids.length < count) {
    const id = globalThis.crypto.getRandomValues(draw)[0] % RANDOM_PREKEY_IDS;
    if (!used.has(id)) {
      used.add(id);
      ids.push(id);
    }
  }
  return ids;
}

export async function verifyBundle(
  bundle: PrekeyBundle,
  list: DeviceList,
  signingJwk: PublicJwk,
): Promise<VerifiedBundle | null> {
  const device = list.devices.find((entry) => entry.id === bundle.device_id);
  const spkJwk = publicJwkOf((bundle.signed_prekey?.public_key_jwk ?? {}) as JsonWebKey);
  const signature = decodeBase64url(bundle.signed_prekey?.signature ?? "");
  if (
    device === undefined ||
    !sameJwk(device.key, publicJwkOf((bundle.device_key ?? {}) as JsonWebKey)) ||
    spkJwk === null ||
    signature === null ||
    !validPrekeyId(bundle.signed_prekey.id)
  ) {
    return null;
  }
  const statement = prekeyStatement(list.user_id, device.id, bundle.signed_prekey.id, spkJwk);
  if (!(await verifyBytes(signingJwk, statement, signature))) {
    return null;
  }
  let opkRaw: Uint8Array<ArrayBuffer> | null = null;
  let opkId = 0;
  if (bundle.one_time_prekey !== null && bundle.one_time_prekey !== undefined) {
    const opkJwk = publicJwkOf((bundle.one_time_prekey.public_key_jwk ?? {}) as JsonWebKey);
    if (opkJwk === null || !validPrekeyId(bundle.one_time_prekey.id)) {
      return null;
    }
    opkRaw = rawPoint(opkJwk);
    opkId = bundle.one_time_prekey.id;
  }
  return {
    userId: list.user_id,
    deviceId: device.id,
    deviceRaw: rawPoint(device.key),
    spkId: bundle.signed_prekey.id,
    spkRaw: rawPoint(spkJwk),
    opkId,
    opkRaw,
  };
}

function x3dhAd(
  initiatorUser: string,
  initiatorDevice: string,
  initiatorRaw: Uint8Array<ArrayBuffer>,
  responderUser: string,
  responderDevice: string,
  responderRaw: Uint8Array<ArrayBuffer>,
): Uint8Array<ArrayBuffer> {
  return concat(
    utf8(`rcord-e2ee-ad-v3:${initiatorUser}:${initiatorDevice}:${responderUser}:${responderDevice}:`),
    initiatorRaw,
    responderRaw,
  );
}

export async function x3dhInitiate(
  own: { userId: string; deviceId: string; device: DhPair },
  bundle: VerifiedBundle,
  ephemeral: DhPair,
): Promise<{ sk: Uint8Array<ArrayBuffer>; ad: Uint8Array<ArrayBuffer> }> {
  const parts = [
    X3DH_PAD,
    await agree(own.device.privateKey, bundle.spkRaw),
    await agree(ephemeral.privateKey, bundle.deviceRaw),
    await agree(ephemeral.privateKey, bundle.spkRaw),
  ];
  if (bundle.opkRaw !== null) {
    parts.push(await agree(ephemeral.privateKey, bundle.opkRaw));
  }
  return {
    sk: await hkdfBytes(concat(...parts), ZERO_SALT, "rcord-e2ee-x3dh-v3", 32),
    ad: x3dhAd(own.userId, own.deviceId, own.device.raw, bundle.userId, bundle.deviceId, bundle.deviceRaw),
  };
}

export async function x3dhRespond(
  own: { userId: string; deviceId: string; device: DhPair; spk: DhPair; opk: DhPair | null },
  peer: { userId: string; deviceId: string; deviceRaw: Uint8Array<ArrayBuffer> },
  ek: Uint8Array<ArrayBuffer>,
): Promise<{ sk: Uint8Array<ArrayBuffer>; ad: Uint8Array<ArrayBuffer> }> {
  const parts = [
    X3DH_PAD,
    await agree(own.spk.privateKey, peer.deviceRaw),
    await agree(own.device.privateKey, ek),
    await agree(own.spk.privateKey, ek),
  ];
  if (own.opk !== null) {
    parts.push(await agree(own.opk.privateKey, ek));
  }
  return {
    sk: await hkdfBytes(concat(...parts), ZERO_SALT, "rcord-e2ee-x3dh-v3", 32),
    ad: x3dhAd(peer.userId, peer.deviceId, peer.deviceRaw, own.userId, own.deviceId, own.device.raw),
  };
}

async function rootStep(
  rootKey: Uint8Array<ArrayBuffer>,
  shared: Uint8Array<ArrayBuffer>,
): Promise<[Uint8Array<ArrayBuffer>, Uint8Array<ArrayBuffer>]> {
  const derived = await hkdfBytes(shared, rootKey, "rcord-e2ee-root-v3", 64);
  return [derived.slice(0, 32), derived.slice(32, 64)];
}

async function chainStep(chain: Uint8Array<ArrayBuffer>): Promise<[Uint8Array<ArrayBuffer>, Uint8Array<ArrayBuffer>]> {
  return [await hmacBytes(chain, Uint8Array.of(1)), await hmacBytes(chain, Uint8Array.of(2))];
}

async function messageCipher(mk: Uint8Array<ArrayBuffer>): Promise<{ key: CryptoKey; iv: Uint8Array<ArrayBuffer> }> {
  const derived = await hkdfBytes(mk, ZERO_SALT, "rcord-e2ee-message-v3", 44);
  return {
    key: await subtle().importKey("raw", derived.slice(0, 32), { name: "AES-GCM" }, false, ["encrypt", "decrypt"]),
    iv: derived.slice(32, 44),
  };
}

export async function startInitiator(
  sk: Uint8Array<ArrayBuffer>,
  ad: Uint8Array<ArrayBuffer>,
  bundle: VerifiedBundle,
  ephemeral: DhPair,
  keys: KeySource,
  now: number,
): Promise<RatchetSession> {
  const sending = await keys();
  const [rootKey, sendChain] = await rootStep(sk, await agree(sending.privateKey, bundle.spkRaw));
  return {
    ad,
    rootKey,
    sending,
    receiving: bundle.spkRaw,
    sendChain,
    receiveChain: null,
    sent: 0,
    received: 0,
    previous: 0,
    skipped: [],
    baseKey: encodeBase64url(ephemeral.raw),
    pending: { ek: ephemeral.raw, spkId: bundle.spkId, opkId: bundle.opkId },
    createdAt: now,
  };
}

export function startResponder(
  sk: Uint8Array<ArrayBuffer>,
  ad: Uint8Array<ArrayBuffer>,
  spk: DhPair,
  ek: Uint8Array<ArrayBuffer>,
  now: number,
): RatchetSession {
  return {
    ad,
    rootKey: sk,
    sending: spk,
    receiving: null,
    sendChain: null,
    receiveChain: null,
    sent: 0,
    received: 0,
    previous: 0,
    skipped: [],
    baseKey: encodeBase64url(ek),
    pending: null,
    createdAt: now,
  };
}

function cloneSession(session: RatchetSession): RatchetSession {
  return { ...session, skipped: [...session.skipped] };
}

export function encodeHeader(header: RatchetHeader): Uint8Array<ArrayBuffer> {
  const base = concat(
    Uint8Array.of(3, header.prekey === null ? 0 : 1),
    bytesFromHex(header.sender),
    bytesFromHex(header.recipient),
    header.dh,
    u32(header.pn),
    u32(header.n),
  );
  return header.prekey === null
    ? base
    : concat(base, header.prekey.ek, u32(header.prekey.spkId), u32(header.prekey.opkId));
}

export function decodeHeader(bytes: Uint8Array<ArrayBuffer>): RatchetHeader | null {
  if (bytes.length !== HEADER_BYTES && bytes.length !== PREKEY_HEADER_BYTES) {
    return null;
  }
  const prekey = bytes[1] === 1;
  if (bytes[0] !== 3 || (bytes[1] !== 0 && !prekey) || prekey !== (bytes.length === PREKEY_HEADER_BYTES)) {
    return null;
  }
  const dh = bytes.slice(18, 83);
  if (!isPoint(dh)) {
    return null;
  }
  const header: RatchetHeader = {
    sender: hex(bytes.subarray(2, 10)),
    recipient: hex(bytes.subarray(10, 18)),
    dh,
    pn: readU32(bytes, 83),
    n: readU32(bytes, 87),
    prekey: null,
  };
  if (!prekey) {
    return header;
  }
  const ek = bytes.slice(91, 156);
  const spkId = readU32(bytes, 156);
  const opkId = readU32(bytes, 160);
  if (!isPoint(ek) || !validPrekeyId(spkId) || (opkId !== 0 && !validPrekeyId(opkId))) {
    return null;
  }
  return { ...header, prekey: { ek, spkId, opkId } };
}

function wrapData(
  session: RatchetSession,
  headerBytes: Uint8Array<ArrayBuffer>,
  digest: Uint8Array<ArrayBuffer>,
): Uint8Array<ArrayBuffer> {
  return concat(utf8("rcord-e2ee-wrap-v3"), session.ad, headerBytes, digest);
}

export async function ratchetSeal(
  session: RatchetSession,
  contentKey: Uint8Array<ArrayBuffer>,
  digest: Uint8Array<ArrayBuffer>,
  sender: string,
  recipient: string,
): Promise<{ session: RatchetSession; header: Uint8Array<ArrayBuffer>; wrapped: Uint8Array<ArrayBuffer> }> {
  if (session.sendChain === null) {
    throw new Error("session cannot send before it receives");
  }
  if (contentKey.length !== CONTENT_KEY_BYTES) {
    throw new Error("content key must be 32 bytes");
  }
  const next = cloneSession(session);
  const [mk, chain] = await chainStep(session.sendChain);
  const header = encodeHeader({
    sender,
    recipient,
    dh: session.sending.raw,
    pn: session.previous,
    n: session.sent,
    prekey: session.pending,
  });
  next.sendChain = chain;
  next.sent = session.sent + 1;
  const cipher = await messageCipher(mk);
  const wrapped = new Uint8Array(
    await subtle().encrypt(
      { name: "AES-GCM", iv: cipher.iv, additionalData: wrapData(session, header, digest) },
      cipher.key,
      contentKey,
    ),
  );
  return { session: next, header, wrapped };
}

function sameBytesOf(left: Uint8Array, right: Uint8Array | null): boolean {
  return right !== null && sameBytes(left, right);
}

async function skipKeys(session: RatchetSession, until: number): Promise<void> {
  if (session.receiveChain === null || session.receiving === null) {
    if (until > 0 && session.receiving !== null) {
      throw new Error("missing receiving chain");
    }
    return;
  }
  if (until < session.received) {
    return;
  }
  const dh = encodeBase64url(session.receiving);
  const kept = session.skipped.filter((entry) => entry.dh === dh).length;
  if (until - session.received + kept > MAX_SKIP) {
    throw new Error("too many skipped messages");
  }
  let chain = session.receiveChain;
  while (session.received < until) {
    const [mk, next] = await chainStep(chain);
    session.skipped.push({ dh, n: session.received, mk });
    chain = next;
    session.received += 1;
  }
  session.receiveChain = chain;
  if (session.skipped.length > MAX_SKIPPED_TOTAL) {
    session.skipped.splice(0, session.skipped.length - MAX_SKIPPED_TOTAL);
  }
}

async function unwrapWith(
  session: RatchetSession,
  mk: Uint8Array<ArrayBuffer>,
  headerBytes: Uint8Array<ArrayBuffer>,
  wrapped: Uint8Array<ArrayBuffer>,
  digest: Uint8Array<ArrayBuffer>,
): Promise<Uint8Array<ArrayBuffer>> {
  const cipher = await messageCipher(mk);
  const opened = new Uint8Array(
    await subtle().decrypt(
      { name: "AES-GCM", iv: cipher.iv, additionalData: wrapData(session, headerBytes, digest) },
      cipher.key,
      wrapped,
    ),
  );
  if (opened.length !== CONTENT_KEY_BYTES) {
    throw new Error("content key must be 32 bytes");
  }
  return opened;
}

export async function ratchetOpen(
  session: RatchetSession,
  headerBytes: Uint8Array<ArrayBuffer>,
  wrapped: Uint8Array<ArrayBuffer>,
  digest: Uint8Array<ArrayBuffer>,
  keys: KeySource,
): Promise<{ session: RatchetSession; contentKey: Uint8Array<ArrayBuffer> }> {
  const header = decodeHeader(headerBytes);
  if (header === null || wrapped.length !== WRAPPED_KEY_BYTES) {
    throw new Error("malformed ratchet header");
  }
  const next = cloneSession(session);
  const dh = encodeBase64url(header.dh);
  const stored = next.skipped.findIndex((entry) => entry.dh === dh && entry.n === header.n);
  if (stored >= 0) {
    const contentKey = await unwrapWith(next, next.skipped[stored].mk, headerBytes, wrapped, digest);
    next.skipped.splice(stored, 1);
    next.pending = null;
    return { session: next, contentKey };
  }
  if (!sameBytesOf(header.dh, next.receiving) || next.receiveChain === null) {
    await skipKeys(next, header.pn);
    next.previous = next.sent;
    next.sent = 0;
    next.received = 0;
    next.receiving = header.dh;
    const [rootKey, receiveChain] = await rootStep(next.rootKey, await agree(next.sending.privateKey, header.dh));
    next.sending = await keys();
    const [nextRoot, sendChain] = await rootStep(rootKey, await agree(next.sending.privateKey, header.dh));
    next.rootKey = nextRoot;
    next.receiveChain = receiveChain;
    next.sendChain = sendChain;
  }
  if (header.n < next.received) {
    throw new Error("message key already used");
  }
  await skipKeys(next, header.n);
  if (next.receiveChain === null) {
    throw new Error("missing receiving chain");
  }
  const [mk, chain] = await chainStep(next.receiveChain);
  const contentKey = await unwrapWith(next, mk, headerBytes, wrapped, digest);
  next.receiveChain = chain;
  next.received += 1;
  next.pending = null;
  return { session: next, contentKey };
}

export function contentData(
  dmId: string,
  authorId: string,
  senderKeyId: string,
  senderDeviceId: string,
): Uint8Array<ArrayBuffer> {
  return utf8(`rcord-e2ee-content-v3:${dmId}:${authorId}:${senderKeyId}:${senderDeviceId}`);
}

export async function contentDigest(
  nonce: Uint8Array<ArrayBuffer>,
  ciphertext: Uint8Array<ArrayBuffer>,
): Promise<Uint8Array<ArrayBuffer>> {
  return sha256(concat(utf8("rcord-e2ee-digest-v3"), nonce, ciphertext));
}

export function newContentId(): string {
  return encodeBase64url(globalThis.crypto.getRandomValues(new Uint8Array(16)));
}

export function readContent(text: string): ContentV3 | null {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null) {
    return null;
  }
  const raw = parsed as Record<string, unknown>;
  const body = fieldText(raw.text, PLAINTEXT_MAX_CHARS);
  const sentAt = raw.sent_at;
  if (
    raw.v !== 3 ||
    body === null ||
    typeof raw.id !== "string" ||
    !CONTENT_ID.test(raw.id) ||
    typeof sentAt !== "number" ||
    !Number.isInteger(sentAt) ||
    sentAt < 0 ||
    !Array.isArray(raw.files) ||
    raw.files.length > SECRET_FILES_MAX
  ) {
    return null;
  }
  const files: SecretFile[] = [];
  for (const entry of raw.files) {
    const file = readSecretFile(entry);
    if (file === null || files.some((known) => known.id === file.id)) {
      return null;
    }
    files.push(file);
  }
  return { v: 3, text: body, files, id: raw.id, sent_at: sentAt };
}

export async function sealContent(
  content: ContentV3,
  aad: Uint8Array<ArrayBuffer>,
  fixed: { key: Uint8Array<ArrayBuffer>; nonce: Uint8Array<ArrayBuffer> } | null = null,
): Promise<SealedContent> {
  if (Array.from(content.text).length > PLAINTEXT_MAX_CHARS || content.files.length > SECRET_FILES_MAX) {
    throw new Error("message too long");
  }
  const key = fixed?.key ?? globalThis.crypto.getRandomValues(new Uint8Array(CONTENT_KEY_BYTES));
  const nonce = fixed?.nonce ?? globalThis.crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
  const material = await subtle().importKey("raw", key, { name: "AES-GCM" }, false, ["encrypt"]);
  const ciphertext = new Uint8Array(
    await subtle().encrypt({ name: "AES-GCM", iv: nonce, additionalData: aad }, material, utf8(JSON.stringify(content))),
  );
  return { ciphertext, nonce, key, digest: await contentDigest(nonce, ciphertext) };
}

export async function openContent(
  ciphertext: Uint8Array<ArrayBuffer>,
  nonce: Uint8Array<ArrayBuffer>,
  key: Uint8Array<ArrayBuffer>,
  aad: Uint8Array<ArrayBuffer>,
): Promise<ContentV3 | null> {
  try {
    const material = await subtle().importKey("raw", key, { name: "AES-GCM" }, false, ["decrypt"]);
    const opened = await subtle().decrypt({ name: "AES-GCM", iv: nonce, additionalData: aad }, material, ciphertext);
    return readContent(decoder.decode(opened));
  } catch {
    return null;
  }
}

export function readSealedV3(value: unknown): SealedV3 | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  if (
    raw.v !== 3 ||
    typeof raw.ciphertext !== "string" ||
    typeof raw.nonce !== "string" ||
    typeof raw.sender_key_id !== "string" ||
    !HEX_KEY_ID.test(raw.sender_key_id) ||
    typeof raw.sender_device_id !== "string" ||
    !HEX_DEVICE.test(raw.sender_device_id) ||
    !Array.isArray(raw.keys) ||
    raw.keys.length < 1 ||
    raw.keys.length > DEVICE_KEYS_MAX
  ) {
    return null;
  }
  const keys: DeviceKeyEntry[] = [];
  for (const entry of raw.keys) {
    if (typeof entry !== "object" || entry === null) {
      return null;
    }
    const item = entry as Record<string, unknown>;
    if (
      typeof item.device_id !== "string" ||
      !HEX_DEVICE.test(item.device_id) ||
      typeof item.header !== "string" ||
      typeof item.key !== "string" ||
      keys.some((known) => known.device_id === item.device_id)
    ) {
      return null;
    }
    keys.push({ device_id: item.device_id, header: item.header, key: item.key });
  }
  return {
    v: 3,
    ciphertext: raw.ciphertext,
    nonce: raw.nonce,
    sender_key_id: raw.sender_key_id,
    sender_device_id: raw.sender_device_id,
    keys,
  };
}

export async function entryDigest(senderDeviceId: string, entry: DeviceKeyEntry): Promise<string> {
  return hex(await sha256(concat(utf8(`rcord-e2ee-replay-v3:${senderDeviceId}:${entry.device_id}:${entry.header}:`), utf8(entry.key))));
}

export async function identitySafetyCode(
  left: SafetyParty,
  right: SafetyParty,
  iterations = SAFETY_ITERATIONS,
): Promise<SafetyCode> {
  const material = (party: SafetyParty) =>
    party.sig === null ? rawPoint(party.dh) : concat(rawPoint(party.dh), rawPoint(party.sig));
  const parties = [left, right].sort((a, b) => compareUserIds(a.user, b.user));
  const groups: string[] = [];
  for (const party of parties) {
    let digest: Uint8Array = concat(Uint8Array.of(0, 3), material(party), utf8(party.user));
    for (let round = 0; round < iterations; round += 1) {
      digest = new Uint8Array(await subtle().digest("SHA-512", concat(digest, material(party))));
    }
    groups.push(...fiveDigitChunks(digest));
  }
  const sorted = [material(left), material(right)].sort(compareBytes);
  const gridDigest = await sha256(concat(utf8("rcord-safety-grid-v3"), sorted[0], sorted[1]));
  return { digits: groups.join(""), groups, emojis: emojiGrid(gridDigest) };
}

export function deviceFingerprint(deviceId: string): string {
  return (deviceId.match(/.{1,4}/g) ?? []).join(" ");
}

export type DeviceTarget = {
  userId: string;
  deviceId: string;
  session: RatchetSession | null;
  bundle: VerifiedBundle | null;
};

export type OwnDevice = { userId: string; deviceId: string; device: DhPair };

export async function sealForDevices(input: {
  content: ContentV3;
  dmId: string;
  senderKeyId: string;
  own: OwnDevice;
  targets: DeviceTarget[];
  keys: KeySource;
  now: number;
  fixed?: { key: Uint8Array<ArrayBuffer>; nonce: Uint8Array<ArrayBuffer> } | null;
}): Promise<{ sealed: SealedV3; sessions: Map<string, RatchetSession> }> {
  if (input.targets.length < 1 || input.targets.length > DEVICE_KEYS_MAX) {
    throw new Error("a v3 message needs between 1 and 10 recipient devices");
  }
  const content = await sealContent(
    input.content,
    contentData(input.dmId, input.own.userId, input.senderKeyId, input.own.deviceId),
    input.fixed ?? null,
  );
  const sessions = new Map<string, RatchetSession>();
  const entries: DeviceKeyEntry[] = [];
  for (const target of input.targets) {
    let session = target.session;
    if (session === null) {
      if (target.bundle === null) {
        throw new Error(`no session nor bundle for device ${target.deviceId}`);
      }
      const ephemeral = await input.keys();
      const agreed = await x3dhInitiate(input.own, target.bundle, ephemeral);
      session = await startInitiator(agreed.sk, agreed.ad, target.bundle, ephemeral, input.keys, input.now);
    }
    const sealed = await ratchetSeal(session, content.key, content.digest, input.own.deviceId, target.deviceId);
    sessions.set(target.deviceId, sealed.session);
    entries.push({ device_id: target.deviceId, header: encodeBase64url(sealed.header), key: encodeBase64url(sealed.wrapped) });
  }
  return {
    sealed: {
      v: 3,
      ciphertext: encodeBase64url(content.ciphertext),
      nonce: encodeBase64url(content.nonce),
      sender_key_id: input.senderKeyId,
      sender_device_id: input.own.deviceId,
      keys: entries,
    },
    sessions,
  };
}

export type OpenOutcome =
  | { status: "ok"; content: ContentV3; sessions: RatchetSession[]; usedOpk: number }
  | { status: "absent" }
  | { status: "failed" };

export async function openForDevice(input: {
  sealed: SealedV3;
  dmId: string;
  authorId: string;
  own: OwnDevice;
  sessions: RatchetSession[];
  sender: { userId: string; deviceId: string; raw: Uint8Array<ArrayBuffer> } | null;
  spk: (id: number) => DhPair | null;
  opk: (id: number) => DhPair | null;
  keys: KeySource;
  now: number;
}): Promise<OpenOutcome> {
  const entry = input.sealed.keys.find((candidate) => candidate.device_id === input.own.deviceId);
  if (entry === undefined) {
    return { status: "absent" };
  }
  const headerBytes = decodeBase64url(entry.header);
  const wrapped = decodeBase64url(entry.key);
  const nonce = decodeBase64url(input.sealed.nonce);
  const ciphertext = decodeBase64url(input.sealed.ciphertext);
  const header = headerBytes === null ? null : decodeHeader(headerBytes);
  if (
    headerBytes === null ||
    header === null ||
    wrapped === null ||
    nonce === null ||
    nonce.length !== NONCE_BYTES ||
    ciphertext === null ||
    header.sender !== input.sealed.sender_device_id ||
    header.recipient !== input.own.deviceId
  ) {
    return { status: "failed" };
  }
  const digest = await contentDigest(nonce, ciphertext);
  const aad = contentData(input.dmId, input.authorId, input.sealed.sender_key_id, input.sealed.sender_device_id);
  const baseKey = header.prekey === null ? null : encodeBase64url(header.prekey.ek);
  const candidates = input.sessions
    .map((session, index) => ({ session, index }))
    .filter((candidate) => baseKey === null || candidate.session.baseKey === baseKey);
  for (const candidate of candidates) {
    try {
      const opened = await ratchetOpen(candidate.session, headerBytes, wrapped, digest, input.keys);
      const content = await openContent(ciphertext, nonce, opened.contentKey, aad);
      if (content === null) {
        continue;
      }
      const rest = input.sessions.filter((_, index) => index !== candidate.index);
      return { status: "ok", content, sessions: [opened.session, ...rest].slice(0, SESSIONS_KEPT), usedOpk: 0 };
    } catch {
      continue;
    }
  }
  if (header.prekey === null || candidates.length > 0 || input.sender === null || input.sender.deviceId !== header.sender) {
    return { status: "failed" };
  }
  const spk = input.spk(header.prekey.spkId);
  const opk = header.prekey.opkId === 0 ? null : input.opk(header.prekey.opkId);
  if (spk === null || (header.prekey.opkId !== 0 && opk === null)) {
    return { status: "failed" };
  }
  try {
    const agreed = await x3dhRespond(
      { ...input.own, spk, opk },
      { userId: input.sender.userId, deviceId: input.sender.deviceId, deviceRaw: input.sender.raw },
      header.prekey.ek,
    );
    const fresh = startResponder(agreed.sk, agreed.ad, spk, header.prekey.ek, input.now);
    const opened = await ratchetOpen(fresh, headerBytes, wrapped, digest, input.keys);
    const content = await openContent(ciphertext, nonce, opened.contentKey, aad);
    if (content === null) {
      return { status: "failed" };
    }
    return {
      status: "ok",
      content,
      sessions: [opened.session, ...input.sessions].slice(0, SESSIONS_KEPT),
      usedOpk: header.prekey.opkId,
    };
  } catch {
    return { status: "failed" };
  }
}
