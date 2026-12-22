import { get, writable, type Readable } from "svelte/store";
import { SOUND_MANIFEST } from "../audio/soundManifest";
import type { SoundId } from "../audio/soundManifest";
import { previewBytes, setSoundOverrides, stopPreviews } from "../audio/soundEngine";
import type { EngineBuffer, SoundOverride } from "../audio/soundEngine";
import { watchMods } from "./guardWatch";
import { blockedFor, currentRegistry, heldRevoked, marketRegistry, revokedHash, wearsRevoked } from "./marketRegistry";
import type { WornMod } from "./marketRegistry";
import { REVOKED_COPY } from "./marketText";
import { MODS_REVISION_KEY, PACKS_FLAG_KEY } from "./packLink";
import { SAFE_MODE_KEY } from "../cssBoot";
import { sanitizeUserCss } from "../customTheme";
import { saveBlob } from "../download";
import { applyGain, limitChannels, loudnessDb, normalizingGain } from "./limiter";
import type { LimitReport } from "./limiter";
import {
  ARCHIVE_MAX_BYTES,
  MOD_ERROR_TEXT,
  RING_MAX_SECONDS,
  SOUND_MAX_SECONDS,
  buildArchive,
  modFileName,
  soundExtension,
  soundLimits,
  soundVerdict,
  verifyArchive,
} from "./modFormat";
import type { AudioContainer, VerifiedMod } from "./modFormat";
import {
  addToStack,
  moveInStack,
  normalizeInStack,
  packsActive,
  readStack,
  removeFromStack,
  resolveWinners,
  toggleInStack,
} from "./packStack";
import type { PackMeta, PackSoundMeta, StackEntry } from "./packStack";

export type SoundReport = LimitReport & { packId: string; gainDb: number };

export type PackState = {
  loaded: boolean;
  error: string | null;
  packs: PackMeta[];
  stack: StackEntry[];
  reports: Record<string, SoundReport>;
};

export type SoundAnalysis = { duration: number; loudnessDb: number | null; gainDb: number };

export type ModCheck =
  | { ok: true; mod: VerifiedMod; analysis: Map<string, SoundAnalysis> }
  | { ok: false; message: string };

export type DraftSound = {
  soundId: string;
  fileName: string;
  bytes: ArrayBuffer;
  container: AudioContainer;
  duration: number;
  size: number;
  loudnessDb: number | null;
  gainDb: number;
};

export type PackDraft = {
  id: "draft";
  modId: string;
  name: string;
  author: string;
  version: string;
  description: string;
  editing: string | null;
  sounds: DraftSound[];
};

const DB_NAME = "rcord-mods";
const DB_VERSION = 1;
const PACKS = "packs";
const SOUNDS = "sounds";
const STATE = "state";
const STACK_ID = "stack";
const DRAFT_ID = "draft";
const DECODE_TOLERANCE_S = 0.25;
const PLAY_GAP_MS = 450;

export const SOUND_IDS: readonly string[] = Object.keys(SOUND_MANIFEST);
const SOUND_ID_SET: ReadonlySet<string> = new Set(SOUND_IDS);

const state = writable<PackState>({ loaded: false, error: null, packs: [], stack: [], reports: {} });

export const packState: Readable<PackState> = { subscribe: state.subscribe };

let loadedRevision: string | null = null;
let loadingPromise: Promise<void> | null = null;
let sequence = 0;
let playing: WornMod[] = [];
const overrideCache = new Map<string, SoundOverride>();

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, value: string | null): void {
  try {
    if (value === null) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, value);
    }
  } catch {
    return;
  }
}

export function modsSafe(): boolean {
  return stored(SAFE_MODE_KEY) === "1";
}

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, DB_VERSION);
    request.onupgradeneeded = () => {
      const db = request.result;
      for (const [name, key] of [
        [PACKS, "id"],
        [SOUNDS, "key"],
        [STATE, "id"],
      ] as const) {
        if (!db.objectStoreNames.contains(name)) {
          db.createObjectStore(name, { keyPath: key });
        }
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("IndexedDB indisponible"));
    request.onblocked = () => reject(new Error("Base locale bloquée par un autre onglet"));
  });
}

async function withStores<T>(
  names: readonly string[],
  mode: IDBTransactionMode,
  run: (stores: Record<string, IDBObjectStore>) => Promise<T> | T,
): Promise<T> {
  const db = await openDb();
  try {
    const transaction = db.transaction([...names], mode);
    const stores: Record<string, IDBObjectStore> = {};
    for (const name of names) {
      stores[name] = transaction.objectStore(name);
    }
    const done = new Promise<void>((resolve, reject) => {
      transaction.oncomplete = () => resolve();
      transaction.onerror = () => reject(transaction.error ?? new Error("Écriture impossible"));
      transaction.onabort = () => reject(transaction.error ?? new Error("Écriture interrompue"));
    });
    done.catch(() => undefined);
    const result = await run(stores);
    await done;
    return result;
  } finally {
    db.close();
  }
}

function requestOf<T>(request: IDBRequest): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result as T);
    request.onerror = () => reject(request.error ?? new Error("Lecture impossible"));
  });
}

function soundKey(packId: string, soundId: string): string {
  return `${packId}/${soundId}`;
}

type Shelf = { packs: PackMeta[]; stack: StackEntry[] };

async function shelfIn(stores: Record<string, IDBObjectStore>): Promise<Shelf> {
  const packs = await requestOf<PackMeta[]>(stores[PACKS].getAll());
  const record = await requestOf<{ entries?: unknown } | undefined>(stores[STATE].get(STACK_ID));
  return { packs, stack: readStack(record?.entries, packs) };
}

async function readAll(): Promise<Shelf> {
  return withStores([PACKS, STATE], "readonly", shelfIn);
}

async function readSoundBytes(packId: string, soundId: string): Promise<ArrayBuffer | null> {
  return withStores([SOUNDS], "readonly", async (stores) => {
    const record = await requestOf<{ bytes?: ArrayBuffer } | undefined>(stores[SOUNDS].get(soundKey(packId, soundId)));
    return record?.bytes ?? null;
  });
}

export function loadPacks(force = false): Promise<void> {
  const revision = stored(MODS_REVISION_KEY);
  if (!force && get(state).loaded && revision === loadedRevision) {
    return Promise.resolve();
  }
  loadingPromise ??= readAll()
    .then(({ packs, stack }) => {
      loadedRevision = revision;
      state.update((value) => ({ ...value, loaded: true, error: null, packs, stack }));
    })
    .catch(() => {
      state.update((value) => ({
        ...value,
        loaded: true,
        error: "La base locale des packs de sons est inaccessible (navigation privée ou stockage plein).",
      }));
    })
    .finally(() => {
      loadingPromise = null;
    });
  return loadingPromise;
}

function channelsOf(buffer: EngineBuffer): Float32Array[] {
  if (buffer.getChannelData === undefined || buffer.numberOfChannels === undefined) {
    return [];
  }
  const channels: Float32Array[] = [];
  for (let index = 0; index < buffer.numberOfChannels; index += 1) {
    channels.push(buffer.getChannelData(index));
  }
  return channels;
}

export function shaper(soundId: string, packId: string, gainDb: number): (buffer: EngineBuffer) => void {
  return (buffer) => {
    const channels = channelsOf(buffer);
    if (channels.length === 0) {
      return;
    }
    applyGain(channels, gainDb);
    const report = limitChannels(channels, buffer.sampleRate ?? 48000);
    state.update((value) => ({ ...value, reports: { ...value.reports, [soundId]: { ...report, packId, gainDb } } }));
  };
}

export async function refreshPackOverrides(): Promise<void> {
  const mine = (sequence += 1);
  await loadPacks();
  const current = get(state);
  if (current.error !== null) {
    playing = [];
    if (mine === sequence) {
      setSoundOverrides(new Map());
    }
    return;
  }
  const usable = current.packs.filter((pack) => heldRevoked("soundpack", pack.id, pack.name, pack.sha256) === null);
  const winners = resolveWinners(current.stack, usable, modsSafe());
  const chosen = new Set([...winners.values()].map((winner) => winner.packId));
  playing = usable.filter((pack) => chosen.has(pack.id));
  if (winners.size > 0) {
    watchMods("soundpack");
  }
  const next = new Map<SoundId, SoundOverride>();
  for (const winner of winners.values()) {
    const cacheKey = `${winner.packId}/${winner.soundId}/${winner.gainDb}`;
    let override = overrideCache.get(cacheKey);
    if (override === undefined) {
      const bytes = await readSoundBytes(winner.packId, winner.soundId).catch(() => null);
      if (bytes === null) {
        continue;
      }
      override = { packId: winner.packId, bytes, shape: shaper(winner.soundId, winner.packId, winner.gainDb) };
      overrideCache.set(cacheKey, override);
    }
    next.set(winner.soundId as SoundId, override);
  }
  for (const key of Array.from(overrideCache.keys())) {
    const [packId, soundId] = key.split("/");
    if (winners.get(soundId)?.packId !== packId) {
      overrideCache.delete(key);
    }
  }
  if (mine === sequence) {
    setSoundOverrides(modsSafe() ? new Map() : next);
  }
}

marketRegistry.subscribe(() => {
  if (wearsRevoked("soundpack", playing)) {
    void refreshPackOverrides();
  }
});

async function publish({ packs, stack }: Shelf): Promise<void> {
  store(PACKS_FLAG_KEY, packsActive(stack, packs) ? "1" : null);
  const revision = `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  store(MODS_REVISION_KEY, revision);
  loadedRevision = revision;
  state.update((value) => ({ ...value, packs, stack }));
  await refreshPackOverrides();
}

async function changeStack(change: (stack: StackEntry[]) => StackEntry[]): Promise<void> {
  const shelf = await withStores([PACKS, STATE], "readwrite", async (stores) => {
    const held = await shelfIn(stores);
    const stack = change(held.stack);
    stores[STATE].put({ id: STACK_ID, entries: stack });
    return { packs: held.packs, stack };
  });
  await publish(shelf);
}

function dropSounds(stores: Record<string, IDBObjectStore>, pack: PackMeta): void {
  stores[PACKS].delete(pack.id);
  for (const sound of pack.sounds) {
    stores[SOUNDS].delete(soundKey(pack.id, sound.id));
  }
}

export async function togglePack(id: string, enabled: boolean): Promise<void> {
  await changeStack((stack) => toggleInStack(stack, id, enabled));
}

export async function setNormalize(id: string, normalize: boolean): Promise<void> {
  await changeStack((stack) => normalizeInStack(stack, id, normalize));
}

export async function movePack(id: string, delta: number): Promise<void> {
  await changeStack((stack) => moveInStack(stack, id, delta));
}

export async function removePack(id: string): Promise<void> {
  const shelf = await withStores([PACKS, SOUNDS, STATE], "readwrite", async (stores) => {
    const { packs, stack } = await shelfIn(stores);
    packs.filter((pack) => pack.id === id).forEach((pack) => dropSounds(stores, pack));
    const left = removeFromStack(stack, id);
    stores[STATE].put({ id: STACK_ID, entries: left });
    return { packs: packs.filter((pack) => pack.id !== id), stack: left };
  });
  await publish(shelf);
}

export function newPackId(): string {
  const bytes = new Uint8Array(8);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

async function decodeChannels(bytes: ArrayBuffer): Promise<{ duration: number; channels: Float32Array[]; sampleRate: number } | null> {
  if (typeof OfflineAudioContext === "undefined") {
    return null;
  }
  try {
    const context = new OfflineAudioContext({ numberOfChannels: 1, length: 1, sampleRate: 48000 });
    const buffer = await context.decodeAudioData(bytes.slice(0));
    const channels: Float32Array[] = [];
    for (let index = 0; index < buffer.numberOfChannels; index += 1) {
      channels.push(buffer.getChannelData(index));
    }
    return { duration: buffer.duration, channels, sampleRate: buffer.sampleRate };
  } catch {
    return null;
  }
}

export async function analyzeSound(bytes: ArrayBuffer, ids: readonly string[], label: string): Promise<SoundAnalysis | string> {
  const decoded = await decodeChannels(bytes);
  if (decoded === null) {
    return `« ${label} » ne peut pas être décodé par ce navigateur : réexportez-le en Ogg Opus, M4A, MP3 ou WAV.`;
  }
  const limit = soundLimits(ids).seconds;
  if (decoded.duration > limit + DECODE_TOLERANCE_S) {
    return `« ${label} » dure ${decoded.duration.toFixed(1).replace(".", ",")} s : ${limit === RING_MAX_SECONDS ? RING_MAX_SECONDS : SOUND_MAX_SECONDS} s au plus.`;
  }
  const measured = loudnessDb(decoded.channels, decoded.sampleRate);
  return { duration: decoded.duration, loudnessDb: measured, gainDb: normalizingGain(measured) };
}

function cssKinds(css: string): readonly string[] {
  return sanitizeUserCss(css).issues.map((issue) => issue.kind);
}

export async function checkModFile(file: File): Promise<ModCheck> {
  if (file.size > ARCHIVE_MAX_BYTES) {
    return { ok: false, message: MOD_ERROR_TEXT["archive-size"] };
  }
  let bytes: Uint8Array;
  try {
    bytes = new Uint8Array(await file.arrayBuffer());
  } catch {
    return { ok: false, message: "Le fichier n'a pas pu être lu." };
  }
  return checkModBytes(bytes);
}

export async function checkModBytes(bytes: Uint8Array, plugins = false): Promise<ModCheck> {
  const verdict = await verifyArchive(bytes, { css: cssKinds, soundIds: SOUND_ID_SET });
  if (!verdict.ok) {
    return { ok: false, message: `${MOD_ERROR_TEXT[verdict.code]} (${verdict.detail})` };
  }
  const mod = verdict.mod;
  if (revokedHash(mod.sha256)) {
    return { ok: false, message: REVOKED_COPY };
  }
  if ((mod.manifest.class === "plugin") !== plugins) {
    return {
      ok: false,
      message: plugins
        ? "Ce fichier est un thème ou un pack de sons : importez-le depuis l'onglet « Apparence et thèmes CSS » ou « Packs de sons »."
        : "Ce fichier est un plugin JavaScript : importez-le depuis l'onglet « Plugins JavaScript (isolés) », qui affiche ses permissions avant de l'activer.",
    };
  }
  const analysis = new Map<string, SoundAnalysis>();
  for (const sound of mod.sounds) {
    if (analysis.has(sound.path)) {
      continue;
    }
    const ids = mod.sounds.filter((entry) => entry.path === sound.path).map((entry) => entry.id);
    const result = await analyzeSound(sound.bytes.slice().buffer, ids, sound.path);
    if (typeof result === "string") {
      return { ok: false, message: result };
    }
    analysis.set(sound.path, result);
  }
  return { ok: true, mod, analysis };
}

export async function installSoundPack(
  mod: VerifiedMod,
  analysis: Map<string, SoundAnalysis>,
  source: "import" | "creator",
): Promise<{ ok: true; replaced: PackMeta | null } | { ok: false; error: string }> {
  if (revokedHash(mod.sha256)) {
    return { ok: false, error: REVOKED_COPY };
  }
  const id = newPackId();
  const sounds: PackSoundMeta[] = mod.sounds.map((sound) => {
    const measured = analysis.get(sound.path);
    return {
      id: sound.id,
      path: sound.path,
      container: sound.container,
      duration: measured?.duration ?? sound.duration,
      size: sound.bytes.length,
      loudnessDb: measured?.loudnessDb ?? null,
      gainDb: measured?.gainDb ?? 0,
    };
  });
  const pack: PackMeta = {
    id,
    modId: mod.manifest.id,
    name: mod.manifest.name,
    version: mod.manifest.version,
    author: mod.manifest.author,
    description: mod.manifest.description,
    sha256: mod.sha256,
    source,
    installedAt: Date.now(),
    bytes: mod.sounds.reduce((sum, sound) => sum + sound.bytes.length, 0),
    sounds,
  };
  const written = await withStores([PACKS, SOUNDS, STATE], "readwrite", async (stores) => {
    const { packs, stack } = await shelfIn(stores);
    const outcome = addToStack(stack, packs, pack);
    if (!outcome.ok) {
      return outcome;
    }
    if (outcome.replaced !== null && blockedFor(currentRegistry(), "soundpack", outcome.replaced.id) !== null) {
      return { ok: false as const, error: "Un pack révoqué par l'administration porte le même identifiant sur cet appareil : supprimez-le avant d'installer celui-ci." };
    }
    if (outcome.replaced !== null) {
      dropSounds(stores, outcome.replaced);
    }
    stores[PACKS].put(pack);
    for (const sound of mod.sounds) {
      stores[SOUNDS].put({ key: soundKey(id, sound.id), bytes: sound.bytes.slice().buffer });
    }
    stores[STATE].put({ id: STACK_ID, entries: outcome.stack });
    return { ...outcome, packs: [...packs.filter((entry) => entry.id !== outcome.replaced?.id), pack] };
  }).catch(() => ({ ok: false as const, error: "Enregistrement impossible : l'espace de stockage du navigateur est peut-être plein." }));
  if (!written.ok) {
    return written;
  }
  await publish(written);
  return revokedHash(mod.sha256) ? { ok: false, error: REVOKED_COPY } : { ok: true, replaced: written.replaced };
}

async function packFiles(pack: PackMeta): Promise<{ sounds: Record<string, string>; files: { path: string; bytes: Uint8Array }[] }> {
  const sounds: Record<string, string> = {};
  const files: { path: string; bytes: Uint8Array }[] = [];
  for (const sound of pack.sounds) {
    const bytes = await readSoundBytes(pack.id, sound.id);
    if (bytes === null) {
      throw new Error(sound.id);
    }
    const path = `sounds/${sound.id}.${soundExtension(sound.container as AudioContainer)}`;
    sounds[sound.id] = path;
    files.push({ path, bytes: new Uint8Array(bytes) });
  }
  return { sounds, files };
}

export async function packArchive(pack: PackMeta, version: string | null = null): Promise<Uint8Array> {
  const { sounds, files } = await packFiles(pack);
  return buildArchive(
    {
      id: pack.modId,
      name: pack.name,
      version: version ?? pack.version,
      author: pack.author,
      description: pack.description,
      class: "soundpack",
      sounds,
    },
    files,
  );
}

export async function exportPack(id: string): Promise<string | null> {
  const pack = get(state).packs.find((entry) => entry.id === id);
  if (pack === undefined) {
    return "Pack introuvable.";
  }
  try {
    const archive = await packArchive(pack);
    saveBlob(new Blob([archive as Uint8Array<ArrayBuffer>], { type: "application/zip" }), modFileName(pack.name));
    return null;
  } catch {
    return "Export impossible : un son du pack est illisible dans la base locale.";
  }
}

export async function previewPackSound(packId: string, soundId: string, gainDb: number, level: number): Promise<boolean> {
  const bytes = await readSoundBytes(packId, soundId).catch(() => null);
  if (bytes === null) {
    return false;
  }
  return (await previewBytes(bytes, level, shaper(soundId, packId, gainDb))) !== null;
}

export async function checkPublishable(bytes: Uint8Array): Promise<ModCheck> {
  const verdict = await verifyArchive(bytes, { css: cssKinds, soundIds: SOUND_ID_SET });
  if (!verdict.ok) {
    return { ok: false, message: `${MOD_ERROR_TEXT[verdict.code]} (${verdict.detail})` };
  }
  return checkModBytes(bytes, verdict.mod.manifest.class === "plugin");
}

export async function previewRemoteSound(bytes: ArrayBuffer, level: number): Promise<boolean> {
  const limit = (buffer: EngineBuffer): void => {
    const channels = channelsOf(buffer);
    if (channels.length > 0) {
      limitChannels(channels, buffer.sampleRate ?? 48000);
    }
  };
  return (await previewBytes(bytes, level, limit)) !== null;
}

export async function previewDraftSound(sound: DraftSound, level: number, normalize: boolean): Promise<boolean> {
  return (await previewBytes(sound.bytes, level, shaper(sound.soundId, "draft", normalize ? sound.gainDb : 0))) !== null;
}

export type PlayStep = { index: number; total: number; soundId: string };

export async function playWholePack(
  packId: string,
  normalize: boolean,
  level: number,
  onStep: (step: PlayStep | null) => void,
  cancelled: () => boolean,
): Promise<void> {
  const pack = get(state).packs.find((entry) => entry.id === packId);
  if (pack === undefined) {
    onStep(null);
    return;
  }
  const ordered = [...pack.sounds].sort((a, b) => SOUND_IDS.indexOf(a.id) - SOUND_IDS.indexOf(b.id));
  for (let index = 0; index < ordered.length; index += 1) {
    if (cancelled()) {
      break;
    }
    const sound = ordered[index];
    onStep({ index, total: ordered.length, soundId: sound.id });
    const bytes = await readSoundBytes(pack.id, sound.id).catch(() => null);
    const duration = bytes === null ? null : await previewBytes(bytes, level, shaper(sound.id, pack.id, normalize ? sound.gainDb : 0));
    const wait = Math.min((duration ?? 0) * 1000, 4000) + PLAY_GAP_MS;
    const until = Date.now() + wait;
    while (Date.now() < until && !cancelled()) {
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  }
  stopPreviews();
  onStep(null);
}

export async function readDraft(): Promise<PackDraft | null> {
  try {
    return await withStores([STATE], "readonly", async (stores) => {
      const record = await requestOf<PackDraft | undefined>(stores[STATE].get(DRAFT_ID));
      return record ?? null;
    });
  } catch {
    return null;
  }
}

export async function saveDraft(draft: PackDraft | null): Promise<void> {
  await withStores([STATE], "readwrite", (stores) => {
    if (draft === null) {
      stores[STATE].delete(DRAFT_ID);
    } else {
      stores[STATE].put(draft);
    }
  });
}

export async function draftFromPack(id: string): Promise<PackDraft | null> {
  const pack = get(state).packs.find((entry) => entry.id === id);
  if (pack === undefined) {
    return null;
  }
  const sounds: DraftSound[] = [];
  for (const sound of pack.sounds) {
    const bytes = await readSoundBytes(pack.id, sound.id);
    if (bytes === null) {
      return null;
    }
    sounds.push({
      soundId: sound.id,
      fileName: sound.path.slice(sound.path.lastIndexOf("/") + 1),
      bytes,
      container: sound.container as AudioContainer,
      duration: sound.duration,
      size: sound.size,
      loudnessDb: sound.loudnessDb,
      gainDb: sound.gainDb,
    });
  }
  return {
    id: "draft",
    modId: pack.modId,
    name: pack.name,
    author: pack.author,
    version: pack.version,
    description: pack.description,
    editing: pack.id,
    sounds,
  };
}

export async function draftSoundFromFile(file: File, soundId: string): Promise<DraftSound | string> {
  const limit = soundLimits([soundId]);
  if (file.size > limit.bytes) {
    return `« ${file.name} » dépasse ${limit.bytes === 1024 * 1024 ? "1 Mo" : "2 Mo"}.`;
  }
  let bytes: ArrayBuffer;
  try {
    bytes = await file.arrayBuffer();
  } catch {
    return `« ${file.name} » n'a pas pu être lu.`;
  }
  const verdict = soundVerdict(new Uint8Array(bytes), [soundId], file.name);
  if (!verdict.ok) {
    return `« ${file.name} » : ${MOD_ERROR_TEXT[verdict.code]}`;
  }
  const analysis = await analyzeSound(bytes, [soundId], file.name);
  if (typeof analysis === "string") {
    return analysis;
  }
  return {
    soundId,
    fileName: file.name.slice(0, 80),
    bytes,
    container: verdict.probe.container,
    duration: analysis.duration,
    size: bytes.byteLength,
    loudnessDb: analysis.loudnessDb,
    gainDb: analysis.gainDb,
  };
}

export async function draftArchive(draft: PackDraft): Promise<Uint8Array> {
  const sounds: Record<string, string> = {};
  const files: { path: string; bytes: Uint8Array }[] = [];
  for (const sound of draft.sounds) {
    const path = `sounds/${sound.soundId}.${soundExtension(sound.container)}`;
    sounds[sound.soundId] = path;
    files.push({ path, bytes: new Uint8Array(sound.bytes) });
  }
  return buildArchive(
    { id: draft.modId, name: draft.name, version: draft.version, author: draft.author, description: draft.description, class: "soundpack", sounds },
    files,
  );
}

export function downloadArchive(archive: Uint8Array, name: string): void {
  saveBlob(new Blob([archive as Uint8Array<ArrayBuffer>], { type: "application/zip" }), modFileName(name));
}
