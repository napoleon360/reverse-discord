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

export type BackupTrust = { peer: string; keyId: string; verified: boolean; decidedAt: number };

export type Keyring = {
  userId: string;
  identity: Identity;
  peers: BackupPeer[];
  trust: BackupTrust[];
  createdAt: number;
};

export type BackupFile = {
  v: 2;
  kind: "rcord-e2ee-backup";
  kdf: "PBKDF2-SHA256";
  iterations: number;
  user_id: string;
  key_id: string;
  created_at: number;
  salt: string;
  nonce: string;
  ciphertext: string;
};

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
export const RECOVERY_MIN_PASSPHRASE = 10;
export const PLAINTEXT_MAX_CHARS = 4000;
export const SECRET_FILES_MAX = 10;
export const SECRET_NAME_MAX_CHARS = 120;
export const SECRET_TYPE_MAX_CHARS = 100;
export const SECRET_FILE_KEY_BYTES = 32;
export const SECRET_FILE_TAG_BYTES = 16;
export const BACKUP_PEERS_MAX = 2_000;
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

function fieldText(value: unknown, max: number): string | null {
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

function hexOf(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

async function checksum(value: unknown): Promise<string> {
  return hexOf(new Uint8Array(await subtle().digest("SHA-256", utf8(JSON.stringify(value)))));
}

function backupData(userId: string, keyId: string, iterations: number): Uint8Array<ArrayBuffer> {
  return utf8(`${BACKUP_AAD_LABEL}${userId}:${keyId}:${iterations}`);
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
  const jwk = await subtle().exportKey("jwk", keyring.identity.privateKey);
  if (typeof jwk.d !== "string") {
    throw new Error("the private key cannot be exported");
  }
  const content = {
    identity: { ...keyring.identity.publicJwk, d: jwk.d },
    peers: keyring.peers.slice(0, BACKUP_PEERS_MAX),
    trust: keyring.trust.slice(0, BACKUP_PEERS_MAX),
  };
  const payload = {
    v: 2,
    user_id: keyring.userId,
    key_id: keyring.identity.keyId,
    created_at: keyring.createdAt,
    checksum: await checksum(content),
    ...content,
  };
  const salt = globalThis.crypto.getRandomValues(new Uint8Array(16));
  const nonce = globalThis.crypto.getRandomValues(new Uint8Array(NONCE_BYTES));
  const key = await passphraseKey(passphrase, salt, iterations);
  const sealed = await subtle().encrypt(
    { name: "AES-GCM", iv: nonce, additionalData: backupData(keyring.userId, keyring.identity.keyId, iterations) },
    key,
    utf8(JSON.stringify(payload)),
  );
  return {
    v: 2,
    kind: "rcord-e2ee-backup",
    kdf: "PBKDF2-SHA256",
    iterations,
    user_id: keyring.userId,
    key_id: keyring.identity.keyId,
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
  if (
    file.v !== 2 ||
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
    typeof file.created_at !== "number" ||
    typeof file.salt !== "string" ||
    typeof file.nonce !== "string" ||
    typeof file.ciphertext !== "string"
  ) {
    return null;
  }
  return {
    v: 2,
    kind: "rcord-e2ee-backup",
    kdf: "PBKDF2-SHA256",
    iterations,
    user_id: file.user_id,
    key_id: file.key_id,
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
    if (
      typeof raw.peer !== "string" ||
      !SNOWFLAKE.test(raw.peer) ||
      typeof raw.keyId !== "string" ||
      !HEX_KEY_ID.test(raw.keyId) ||
      typeof raw.verified !== "boolean" ||
      typeof raw.decidedAt !== "number"
    ) {
      return null;
    }
    trust.push({ peer: raw.peer, keyId: raw.keyId, verified: raw.verified, decidedAt: raw.decidedAt });
  }
  return trust;
}

export async function importKeyring(file: BackupFile, passphrase: string, expectedUser: string): Promise<Keyring> {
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
      { name: "AES-GCM", iv: nonce, additionalData: backupData(file.user_id, file.key_id, file.iterations) },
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
  const identity = (payload.identity ?? {}) as Partial<PrivateJwk>;
  const publicJwk = publicJwkOf(identity as JsonWebKey);
  const peers = readPeers(payload.peers);
  const trust = readTrust(payload.trust);
  if (
    payload.v !== 2 ||
    payload.user_id !== file.user_id ||
    payload.key_id !== file.key_id ||
    publicJwk === null ||
    typeof identity.d !== "string" ||
    peers === null ||
    trust === null
  ) {
    throw new Error("Sauvegarde incohérente.");
  }
  const expectedChecksum = await checksum({ identity: payload.identity, peers: payload.peers, trust: payload.trust });
  if (payload.checksum !== expectedChecksum || (await keyIdOf(publicJwk)) !== file.key_id) {
    throw new Error("Sauvegarde incohérente.");
  }
  for (const peer of peers) {
    if ((await keyIdOf(peer.publicJwk)) !== peer.keyId) {
      throw new Error("Sauvegarde incohérente : une clé de correspondant ne correspond pas à son empreinte.");
    }
  }
  return {
    userId: file.user_id,
    identity: { privateKey: await importPrivateKey({ ...publicJwk, d: identity.d }), publicJwk, keyId: file.key_id },
    peers,
    trust,
    createdAt: typeof payload.created_at === "number" ? payload.created_at : file.created_at,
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
