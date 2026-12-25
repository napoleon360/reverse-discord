import { get, writable } from "svelte/store";
import { ApiError, SEALED_FILE_NAME, UPLOAD_ABORTED, getBaseUrl, getToken, idSegment, plainPlace, refreshSession, request, toApiError } from "./api";
import type { Attachment, Id, UploadTarget } from "./api";
import { SEALED_RECORD_BYTES, newSealPlan, sealedLength } from "./chunkCrypto";
import type { SealPlan } from "./chunkCrypto";
import { displayName, formatBytes } from "./format";
import { prunedRemembered, readRemembered, restoredSpoiler, withSpoiler } from "./transferMemory";
import type { Remembered } from "./transferMemory";
import { app, liveTransfers, selectChannel, selectDm, selectGuild, transferEngineLoaded } from "./store";
import type { WorkerJob, WorkerReply } from "./transferWorker";

export type TransferState =
  | "queued"
  | "hashing"
  | "sending"
  | "paused"
  | "offline"
  | "completing"
  | "done"
  | "failed"
  | "interrupted";

export type Transfer = {
  key: number;
  targetKey: string;
  target: UploadTarget;
  guildId: Id | null;
  place: string;
  name: string;
  size: number;
  sent: number;
  rate: number;
  hashed: number;
  state: TransferState;
  error: string | null;
  attachment: Attachment | null;
  sealed: boolean;
  spoiler: boolean;
  sessionId: Id | null;
  claimed: boolean;
  held: boolean;
};

export type SealedMeta = {
  format: 2;
  key: string;
  iv: string;
  fid: string;
  chunk: number;
  digest: string;
  size: number;
};

export type TransferOutcome = { attachment: Attachment; sealed: SealedMeta | null };

export type UploadLimits = {
  max_file_bytes: number;
  ceiling_bytes: number;
  direct_max_bytes: number;
  chunk_min_bytes: number;
  chunk_max_bytes: number;
  allowance_bytes: number;
  storage_quota_bytes: number | null;
  storage_remaining_bytes: number | null;
  open_sessions: number;
  sessions_max: number;
};

type SessionView = {
  id: Id;
  filename: string;
  total_size: number;
  chunk_size: number;
  chunk_count: number;
  sha256: string;
  channel_id: Id | null;
  dm_id: Id | null;
  encrypted: boolean;
  spoiler: boolean;
  received: number[];
  received_bytes: number;
  state: "open" | "completing" | "done";
  expires_at: number;
  attachment?: Attachment | null;
};

type Run = {
  file: File | null;
  plan: SealPlan | null;
  digest: string | null;
  session: SessionView | null;
  requests: Set<XMLHttpRequest>;
  loaded: Map<number, number>;
  confirmed: number;
  paused: boolean;
  cancelled: boolean;
  active: boolean;
  wake: (() => void) | null;
  waiters: { resolve: (outcome: TransferOutcome) => void; reject: (failure: unknown) => void }[];
  outcome: TransferOutcome | null;
  listeners: Set<(fraction: number) => void>;
  sample: { at: number; bytes: number };
  held: boolean;
};

export const CHUNK_BYTES = 4 * 1024 * 1024;
export const CHUNKS_IN_FLIGHT = 3;
export const ACTIVE_TRANSFERS = 2;
const BACKOFF_MS = [1_000, 2_000, 4_000, 8_000, 15_000];
const STORAGE_PREFIX = "rcord.transfers.v1:";
const LIMITS_CODE: Record<number, string> = {
  40148: "Vous avez déjà 10 envois en cours : terminez-en ou annulez-en un.",
  40149: "Un morceau du fichier a changé pendant l'envoi : recommencez l'envoi.",
  40150: "Le fichier reçu ne correspond pas à l'original : l'envoi a été abandonné.",
  40151: "Des morceaux du fichier manquent encore.",
  40063: "Espace de stockage insuffisant pour ce fichier.",
  40037: "Ce fichier ne peut pas être envoyé dans cette conversation.",
};

export const transfers = writable<Transfer[]>([]);

const runs = new Map<number, Run>();
let nextKey = 1;
let worker: Worker | null = null;
let nextJob = 1;
const jobs = new Map<number, { resolve: (reply: WorkerReply) => void; progress?: (done: number) => void }>();

class Paused extends Error {}

function encode(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function patch(key: number, change: Partial<Transfer>): void {
  transfers.update((list) => list.map((entry) => (entry.key === key ? { ...entry, ...change } : entry)));
}

function entryOf(key: number): Transfer | undefined {
  return get(transfers).find((entry) => entry.key === key);
}

transfers.subscribe((list) => liveTransfers.set(list.filter((entry) => !entry.claimed).length));

function targetKeyOf(target: UploadTarget): string {
  return "channelId" in target ? `channel:${target.channelId}` : `dm:${target.dmId}`;
}

function placeOf(target: UploadTarget): { place: string; guildId: Id | null } {
  const state = get(app);
  if ("channelId" in target) {
    const channel = state.channels.find((entry) => entry.id === target.channelId);
    return { place: channel === undefined ? "Salon" : `#${channel.name}`, guildId: channel?.guild_id ?? state.activeGuildId };
  }
  const dm = state.dms.find((entry) => entry.id === target.dmId);
  if (dm === undefined) {
    return { place: "Message privé", guildId: null };
  }
  const self = state.user?.id ?? null;
  const others = dm.recipients.filter((user) => user.id !== self);
  return { place: dm.name ?? (others.map((user) => displayName(user)).join(", ") || "Message privé"), guildId: null };
}

function storageKey(): string | null {
  const self = get(app).user?.id ?? null;
  return self === null ? null : `${STORAGE_PREFIX}${self}`;
}

function remembered(): Remembered[] {
  const key = storageKey();
  if (key === null) {
    return [];
  }
  try {
    return readRemembered(localStorage.getItem(key));
  } catch {
    return [];
  }
}

function writeRemembered(list: Remembered[]): void {
  const key = storageKey();
  if (key === null) {
    return;
  }
  try {
    if (list.length === 0) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, JSON.stringify(list));
    }
  } catch {
    return;
  }
}

function remember(entry: Remembered): void {
  writeRemembered([...remembered().filter((known) => known.id !== entry.id), entry]);
}

function forget(sessionId: Id | null): void {
  if (sessionId !== null) {
    writeRemembered(remembered().filter((known) => known.id !== sessionId));
  }
}

export function describeTransferFailure(failure: unknown): string {
  if (failure instanceof ApiError) {
    if (failure.code !== null && LIMITS_CODE[failure.code] !== undefined) {
      return LIMITS_CODE[failure.code];
    }
    if (failure.status === 413) {
      return "Fichier trop volumineux pour cette instance ou espace de stockage épuisé.";
    }
    if (failure.status === 404) {
      return "Cet envoi a expiré ou n'existe plus sur le serveur.";
    }
    if (failure.status === 403) {
      return "Vous n'avez pas la permission de joindre des fichiers ici.";
    }
    if (failure.status === 429) {
      return "Trop d'envois, réessayez dans un instant.";
    }
    if (failure.status === UPLOAD_ABORTED) {
      return "Envoi annulé";
    }
    if (failure.status === 0) {
      return "Serveur injoignable : vérifiez votre connexion.";
    }
    return "Envoi refusé par le serveur.";
  }
  if (failure instanceof TypeError) {
    return "Serveur injoignable : vérifiez votre connexion.";
  }
  if (failure instanceof Error && failure.message !== "") {
    return failure.message;
  }
  return "Envoi impossible";
}

function workerOf(): Worker {
  if (worker === null) {
    worker = new Worker(new URL("./transferWorker.ts", import.meta.url), { type: "module", name: "rcord-transferts" });
    worker.onmessage = (event: MessageEvent<WorkerReply>) => {
      const reply = event.data;
      const job = jobs.get(reply.id);
      if (job === undefined) {
        return;
      }
      if (reply.kind === "progress") {
        job.progress?.(reply.done);
        return;
      }
      jobs.delete(reply.id);
      job.resolve(reply);
    };
  }
  return worker;
}

function delegate(job: WorkerJob, progress?: (done: number) => void): Promise<WorkerReply> {
  return new Promise((resolve) => {
    jobs.set(job.id, { resolve, progress });
    workerOf().postMessage(job);
  });
}

async function digestOf(file: Blob, plan: SealPlan | null, progress: (done: number) => void): Promise<{ hex: string; length: number }> {
  const reply = await delegate({ kind: "hash", id: nextJob++, file, plan }, progress);
  if (reply.kind !== "hashed") {
    throw new Error(reply.kind === "failed" ? reply.message : "Préparation impossible");
  }
  return { hex: reply.hex, length: reply.length };
}

async function sealedPiece(file: Blob, plan: SealPlan, start: number, end: number): Promise<ArrayBuffer> {
  const reply = await delegate({ kind: "seal", id: nextJob++, file, plan, start, end });
  if (reply.kind !== "sealed") {
    throw new Error(reply.kind === "failed" ? reply.message : "Chiffrement impossible");
  }
  return reply.bytes;
}

export function fetchLimits(): Promise<UploadLimits> {
  return request<UploadLimits>("GET", "/uploads/limits");
}

function sessionPath(sessionId: Id, suffix = ""): string {
  return `/uploads/sessions/${idSegment(sessionId)}${suffix}`;
}

function progressOf(key: number, run: Run): void {
  const entry = entryOf(key);
  if (entry === undefined || run.session === null) {
    return;
  }
  let inFlight = 0;
  for (const loaded of run.loaded.values()) {
    inFlight += loaded;
  }
  const sent = Math.min(run.session.total_size, run.confirmed + inFlight);
  const now = performance.now();
  let rate = entry.rate;
  if (now - run.sample.at >= 500) {
    const instant = ((sent - run.sample.bytes) * 1000) / (now - run.sample.at);
    rate = entry.rate === 0 ? Math.max(0, instant) : Math.max(0, 0.7 * entry.rate + 0.3 * instant);
    run.sample = { at: now, bytes: sent };
  }
  patch(key, { sent, rate });
  for (const listener of run.listeners) {
    listener(run.session.total_size === 0 ? 0 : sent / run.session.total_size);
  }
}

function chunkBounds(session: SessionView, index: number): [number, number] {
  const start = index * session.chunk_size;
  return [start, Math.min(session.total_size, start + session.chunk_size)];
}

async function putChunk(key: number, run: Run, index: number, body: Blob | ArrayBuffer, retried = false): Promise<void> {
  const session = run.session;
  if (session === null) {
    throw new Error("Envoi introuvable");
  }
  const target = entryOf(key)?.target;
  if (run.plan === null && target !== undefined && "dmId" in target) {
    await plainPlace(target.dmId);
  }
  if (run.paused || run.cancelled) {
    throw new Paused();
  }
  return new Promise<void>((resolve, reject) => {
    const transfer = new XMLHttpRequest();
    run.requests.add(transfer);
    transfer.open("PUT", `${getBaseUrl()}/api/v1${sessionPath(session.id, `/chunks/${index}`)}`);
    const bearer = getToken();
    if (bearer !== null) {
      transfer.setRequestHeader("authorization", `Bearer ${bearer}`);
    }
    transfer.setRequestHeader("content-type", "application/octet-stream");
    transfer.upload.onprogress = (event: ProgressEvent) => {
      run.loaded.set(index, event.loaded);
      progressOf(key, run);
    };
    const settle = (): void => {
      run.requests.delete(transfer);
      run.loaded.delete(index);
    };
    transfer.onload = () => {
      settle();
      if (transfer.status >= 200 && transfer.status < 300) {
        run.confirmed += chunkBounds(session, index)[1] - chunkBounds(session, index)[0];
        progressOf(key, run);
        resolve();
        return;
      }
      const failure = toApiError(transfer.status, transfer.responseText);
      if (failure.code === 40001 && !retried) {
        void refreshSession().then((outcome) =>
          outcome === "renewed" ? putChunk(key, run, index, body, true).then(resolve, reject) : reject(failure),
        );
        return;
      }
      if (failure.status === 429) {
        const wait = Math.min(30, Math.max(1, failure.retryAfter ?? 1)) * 1000;
        setTimeout(() => {
          if (run.paused || run.cancelled) {
            reject(new Paused());
          } else {
            putChunk(key, run, index, body, retried).then(resolve, reject);
          }
        }, wait);
        return;
      }
      reject(failure);
    };
    transfer.onerror = () => {
      settle();
      reject(new ApiError(0, null, "Connexion perdue"));
    };
    transfer.onabort = () => {
      settle();
      reject(new Paused());
    };
    transfer.send(body);
  });
}

async function bodyOf(run: Run, index: number): Promise<Blob | ArrayBuffer> {
  if (run.file === null || run.session === null) {
    throw new Error("Choisissez de nouveau le fichier pour reprendre l'envoi.");
  }
  const [start, end] = chunkBounds(run.session, index);
  return run.plan === null ? run.file.slice(start, end) : sealedPiece(run.file, run.plan, start, end);
}

async function sendMissing(key: number, run: Run): Promise<void> {
  const session = run.session;
  if (session === null) {
    return;
  }
  const received = new Set(session.received);
  run.confirmed = session.received.reduce((sum, index) => {
    const [start, end] = chunkBounds(session, index);
    return sum + (end - start);
  }, 0);
  run.loaded.clear();
  run.sample = { at: performance.now(), bytes: run.confirmed };
  progressOf(key, run);
  const missing: number[] = [];
  for (let index = 0; index < session.chunk_count; index += 1) {
    if (!received.has(index)) {
      missing.push(index);
    }
  }
  let next = 0;
  let failure: unknown = null;
  const lane = async (): Promise<void> => {
    while (failure === null && next < missing.length && !run.paused && !run.cancelled) {
      const index = missing[next];
      next += 1;
      try {
        await putChunk(key, run, index, await bodyOf(run, index));
        session.received.push(index);
      } catch (caught) {
        if (failure === null) {
          failure = caught;
          for (const pending of run.requests) {
            pending.abort();
          }
        }
      }
    }
  };
  await Promise.all(Array.from({ length: CHUNKS_IN_FLIGHT }, () => lane()));
  if (failure !== null) {
    throw failure;
  }
  if (run.paused || run.cancelled) {
    throw new Paused();
  }
}

async function refreshed(run: Run): Promise<SessionView> {
  if (run.session === null) {
    throw new Error("Envoi introuvable");
  }
  run.session = await request<SessionView>("GET", sessionPath(run.session.id));
  return run.session;
}

const TRANSIENT_STATUSES = new Set([0, 502, 503, 504]);

function offline(failure: unknown): boolean {
  return (failure instanceof ApiError && TRANSIENT_STATUSES.has(failure.status)) || (failure instanceof TypeError && !(failure instanceof ApiError));
}

async function admitted(file: File, plan: SealPlan | null): Promise<void> {
  const limits = await fetchLimits();
  const length = plan === null ? file.size : sealedLength(file.size, plan.record);
  if (length > limits.max_file_bytes) {
    throw new Error(`Fichier trop volumineux : ${formatBytes(limits.max_file_bytes)} au maximum par fichier sur cette instance.`);
  }
  if (length > limits.allowance_bytes) {
    throw new Error(`Espace de stockage insuffisant : il reste ${formatBytes(limits.allowance_bytes)} pour vos fichiers.`);
  }
  if (limits.open_sessions >= limits.sessions_max) {
    throw new Error(LIMITS_CODE[40148]);
  }
}

async function waitForServer(key: number, run: Run): Promise<void> {
  patch(key, { state: "offline", rate: 0, error: null });
  for (let attempt = 0; ; attempt += 1) {
    await new Promise<void>((resume) => {
      const delay = BACKOFF_MS[Math.min(attempt, BACKOFF_MS.length - 1)];
      const timer = setTimeout(done, delay);
      function done(): void {
        clearTimeout(timer);
        removeEventListener("online", done);
        run.wake = null;
        resume();
      }
      addEventListener("online", done);
      run.wake = done;
    });
    if (run.paused || run.cancelled) {
      throw new Paused();
    }
    try {
      await refreshed(run);
      return;
    } catch (failure) {
      if (!offline(failure)) {
        throw failure;
      }
    }
  }
}

async function complete(key: number, run: Run): Promise<Attachment> {
  if (run.session === null) {
    throw new Error("Envoi introuvable");
  }
  patch(key, { state: "completing", rate: 0 });
  for (let attempt = 0; attempt < 3; attempt += 1) {
    try {
      return await request<Attachment>("POST", sessionPath(run.session.id, "/complete"), {});
    } catch (failure) {
      if (failure instanceof ApiError && failure.code === 40151) {
        await refreshed(run);
        patch(key, { state: "sending" });
        await sendMissing(key, run);
        patch(key, { state: "completing" });
        continue;
      }
      if (offline(failure) || (failure instanceof ApiError && failure.status === 400 && failure.code === 40000)) {
        const settled = await settledSession(key, run);
        if (settled !== null) {
          return settled;
        }
        if (!offline(failure)) {
          throw failure;
        }
        continue;
      }
      throw failure;
    }
  }
  throw new Error("La finalisation de l'envoi a échoué, réessayez.");
}

async function settledSession(key: number, run: Run): Promise<Attachment | null> {
  for (let attempt = 0; attempt < 120; attempt += 1) {
    let session: SessionView;
    try {
      session = await refreshed(run);
    } catch (failure) {
      if (!offline(failure)) {
        throw failure;
      }
      await waitForServer(key, run);
      patch(key, { state: "completing" });
      continue;
    }
    if (session.state === "done" && session.attachment) {
      return session.attachment;
    }
    if (session.state === "open") {
      return null;
    }
    await new Promise((resume) => setTimeout(resume, 1_000));
  }
  return null;
}

function presentable(failure: unknown): unknown {
  if (failure instanceof ApiError && (LIMITS_CODE[failure.code ?? 0] !== undefined || [0, 400, 404, 502, 503, 504].includes(failure.status))) {
    return new Error(describeTransferFailure(failure));
  }
  return failure;
}

function finish(run: Run, outcome: TransferOutcome | null, failure: unknown): void {
  run.active = false;
  run.outcome = outcome;
  for (const waiter of run.waiters.splice(0)) {
    if (outcome !== null) {
      waiter.resolve(outcome);
    } else {
      waiter.reject(presentable(failure));
    }
  }
  pump();
}

function sealedMeta(run: Run): SealedMeta | null {
  if (run.plan === null || run.digest === null) {
    return null;
  }
  const digest = new Uint8Array(32);
  for (let at = 0; at < 32; at += 1) {
    digest[at] = Number.parseInt(run.digest.slice(at * 2, at * 2 + 2), 16);
  }
  return {
    format: 2,
    key: encode(run.plan.key),
    iv: encode(run.plan.iv),
    fid: encode(run.plan.fid),
    chunk: run.plan.record,
    digest: encode(digest),
    size: run.plan.size,
  };
}

async function drive(key: number): Promise<void> {
  const run = runs.get(key);
  const entry = entryOf(key);
  if (run === undefined || entry === undefined) {
    return;
  }
  run.active = true;
  try {
    if (run.session === null) {
      if (run.file === null) {
        throw new Error("Fichier introuvable");
      }
      patch(key, { state: "hashing", hashed: 0, error: null });
      const file = run.file;
      await admitted(file, run.plan);
      const digest = await digestOf(file, run.plan, (done) => patch(key, { hashed: file.size === 0 ? 1 : Math.min(1, done / file.size) }));
      if (run.cancelled) {
        throw new ApiError(UPLOAD_ABORTED, null, "Envoi annulé");
      }
      run.digest = digest.hex;
      const target = entry.target;
      const session = await request<SessionView>("POST", "/uploads/sessions", {
        filename: run.plan !== null ? SEALED_FILE_NAME : file.name === "" ? "fichier" : file.name,
        total_size: digest.length,
        chunk_size: CHUNK_BYTES,
        sha256: digest.hex,
        channel_id: "channelId" in target ? target.channelId : undefined,
        dm_id: "dmId" in target ? target.dmId : undefined,
        encrypted: run.plan !== null,
        spoiler: run.plan === null && (entryOf(key)?.spoiler ?? entry.spoiler),
        content_type: run.plan === null && file.type !== "" ? file.type : undefined,
      });
      run.session = session;
      if (run.cancelled) {
        void request<void>("DELETE", sessionPath(session.id)).catch(() => undefined);
        throw new ApiError(UPLOAD_ABORTED, null, "Envoi annulé");
      }
      patch(key, { sessionId: session.id, size: session.total_size });
      if (run.plan === null) {
        remember({ id: session.id, place: entry.place, guildId: entry.guildId, spoiler: entryOf(key)?.spoiler ?? entry.spoiler });
      }
    }
    for (;;) {
      if (run.paused) {
        throw new Paused();
      }
      patch(key, { state: "sending", error: null });
      try {
        await sendMissing(key, run);
        break;
      } catch (failure) {
        if (!offline(failure)) {
          throw failure;
        }
        await waitForServer(key, run);
      }
    }
    const attachment = await complete(key, run);
    forget(run.session?.id ?? null);
    patch(key, { state: "done", attachment, sent: entryOf(key)?.size ?? 0, rate: 0, error: null });
    finish(run, { attachment, sealed: sealedMeta(run) }, null);
    if (!run.held) {
      drop(key);
    }
  } catch (failure) {
    if (run.cancelled) {
      finish(run, null, new ApiError(UPLOAD_ABORTED, null, "Envoi annulé"));
      return;
    }
    if (failure instanceof Paused) {
      run.active = false;
      patch(key, { state: "paused", rate: 0 });
      pump();
      return;
    }
    const gone = failure instanceof ApiError && (failure.status === 404 || failure.code === 40150);
    const sessionId = run.session?.id ?? null;
    if (!gone && sessionId !== null) {
      void request<void>("DELETE", sessionPath(sessionId)).catch(() => undefined);
    }
    forget(sessionId);
    patch(key, { state: "failed", rate: 0, error: describeTransferFailure(failure) });
    finish(run, null, failure);
    if (!run.held) {
      drop(key);
    }
  }
}

function pump(): void {
  const list = get(transfers);
  let active = list.filter((entry) => runs.get(entry.key)?.active === true).length;
  for (const entry of list) {
    if (active >= ACTIVE_TRANSFERS) {
      return;
    }
    const run = runs.get(entry.key);
    if (entry.state === "queued" && run !== undefined && !run.active) {
      active += 1;
      run.active = true;
      void drive(entry.key);
    }
  }
}

function newRun(file: File | null, plan: SealPlan | null, held: boolean): Run {
  return {
    file,
    plan,
    digest: null,
    session: null,
    requests: new Set(),
    loaded: new Map(),
    confirmed: 0,
    paused: false,
    cancelled: false,
    active: false,
    wake: null,
    waiters: [],
    outcome: null,
    listeners: new Set(),
    sample: { at: 0, bytes: 0 },
    held,
  };
}

export type StartOptions = {
  target: UploadTarget;
  file: File;
  spoiler?: boolean;
  sealFor?: Id | null;
  onProgress?: (fraction: number) => void;
  held?: boolean;
};

export function startTransfer(options: StartOptions): { key: number; done: Promise<TransferOutcome> } {
  const key = nextKey++;
  const plan = options.sealFor ? newSealPlan(options.sealFor, options.file.size, SEALED_RECORD_BYTES) : null;
  const run = newRun(options.file, plan, options.held === true);
  if (options.onProgress !== undefined) {
    run.listeners.add(options.onProgress);
  }
  runs.set(key, run);
  const { place, guildId } = placeOf(options.target);
  transfers.update((list) => [
    ...list,
    {
      key,
      targetKey: targetKeyOf(options.target),
      target: options.target,
      guildId,
      place,
      name: options.file.name === "" ? "fichier" : options.file.name,
      size: options.file.size,
      sent: 0,
      rate: 0,
      hashed: 0,
      state: "queued",
      error: null,
      attachment: null,
      sealed: plan !== null,
      spoiler: options.spoiler === true,
      sessionId: null,
      claimed: options.held === true,
      held: options.held === true,
    },
  ]);
  const done = outcome(key);
  pump();
  return { key, done };
}

function halt(): void {
  for (const run of runs.values()) {
    run.cancelled = true;
    run.wake?.();
    for (const pending of run.requests) {
      pending.abort();
    }
    if (!run.active && run.outcome === null) {
      finish(run, null, new ApiError(UPLOAD_ABORTED, null, "Envoi annulé"));
    }
  }
  runs.clear();
  transfers.set([]);
}

export async function abandonTransfers(): Promise<void> {
  const ids = new Set(remembered().map((entry) => entry.id));
  for (const run of runs.values()) {
    if (run.session !== null && run.outcome === null) {
      ids.add(run.session.id);
    }
  }
  halt();
  writeRemembered([]);
  await Promise.all([...ids].map((id) => request<void>("DELETE", sessionPath(id)).catch(() => undefined)));
}

let owner: Id | null = null;
transferEngineLoaded.set(true);

app.subscribe((state) => {
  const current = state.user?.id ?? null;
  if (owner !== null && current !== owner) {
    halt();
  }
  owner = current;
});

export function outcome(key: number): Promise<TransferOutcome> {
  const run = runs.get(key);
  if (run === undefined) {
    return Promise.reject(new Error("Envoi introuvable"));
  }
  if (run.outcome !== null) {
    return Promise.resolve(run.outcome);
  }
  return new Promise((resolve, reject) => {
    run.waiters.push({ resolve, reject });
  });
}

export function watch(key: number, listener: (fraction: number) => void): () => void {
  const run = runs.get(key);
  run?.listeners.add(listener);
  return () => run?.listeners.delete(listener);
}

export function pauseTransfer(key: number): void {
  const run = runs.get(key);
  const entry = entryOf(key);
  if (run === undefined || entry === undefined || entry.state === "done" || entry.state === "failed") {
    return;
  }
  run.paused = true;
  if (entry.state === "queued" || entry.state === "offline") {
    run.wake?.();
    patch(key, { state: "paused", rate: 0 });
  }
  for (const pending of run.requests) {
    pending.abort();
  }
}

export function resumeTransfer(key: number): void {
  const run = runs.get(key);
  const entry = entryOf(key);
  if (run === undefined || entry === undefined || run.file === null) {
    return;
  }
  if (entry.state === "offline") {
    run.wake?.();
    return;
  }
  if (entry.state !== "paused") {
    return;
  }
  run.paused = false;
  const refresh = run.session === null ? Promise.resolve() : refreshed(run).then(() => undefined);
  patch(key, { state: "queued", error: null });
  void refresh.then(
    () => pump(),
    (failure: unknown) => {
      if (offline(failure)) {
        pump();
        return;
      }
      patch(key, { state: "failed", error: describeTransferFailure(failure) });
    },
  );
}

export function cancelTransfer(key: number): void {
  const run = runs.get(key);
  const entry = entryOf(key);
  if (run === undefined || entry === undefined) {
    return;
  }
  run.cancelled = true;
  run.wake?.();
  for (const pending of run.requests) {
    pending.abort();
  }
  const sessionId = run.session?.id ?? entry.sessionId;
  if (sessionId !== null && entry.state !== "done") {
    void request<void>("DELETE", sessionPath(sessionId)).catch(() => undefined);
  }
  forget(sessionId);
  if (!run.active && run.outcome === null) {
    finish(run, null, new ApiError(UPLOAD_ABORTED, null, "Envoi annulé"));
  }
  drop(key);
}

function drop(key: number): void {
  runs.delete(key);
  transfers.update((list) => list.filter((entry) => entry.key !== key));
  pump();
}

export function releaseTransfer(key: number): void {
  const entry = entryOf(key);
  if (entry === undefined) {
    return;
  }
  if (entry.state === "done" || entry.state === "failed") {
    drop(key);
  } else {
    cancelTransfer(key);
  }
}

export function detachTransfer(key: number): void {
  patch(key, { claimed: false });
}

export function markTransferSpoiler(key: number, spoiler: boolean): void {
  const entry = entryOf(key);
  if (entry === undefined || entry.sealed || entry.spoiler === spoiler) {
    return;
  }
  patch(key, { spoiler });
  const sessionId = entry.sessionId;
  if (sessionId !== null) {
    writeRemembered(withSpoiler(remembered(), sessionId, spoiler));
  }
}

export function claimTransfers(targetKey: string, room: number): Transfer[] {
  const claimed = get(transfers)
    .filter((entry) => entry.held && entry.targetKey === targetKey && !entry.claimed && entry.state !== "failed")
    .slice(0, Math.max(0, room));
  for (const entry of claimed) {
    patch(entry.key, { claimed: true });
  }
  return claimed;
}

export async function resumeWith(key: number, file: File): Promise<string | null> {
  const run = runs.get(key);
  const entry = entryOf(key);
  if (run === undefined || entry === undefined || run.session === null || entry.sealed) {
    return "Cet envoi ne peut plus reprendre.";
  }
  if (file.size !== run.session.total_size) {
    return `« ${file.name} » ne correspond pas à l'envoi interrompu (${formatBytes(run.session.total_size)} attendus).`;
  }
  patch(key, { state: "hashing", hashed: 0, error: null });
  let digest: string;
  try {
    digest = (await digestOf(file, null, (done) => patch(key, { hashed: file.size === 0 ? 1 : Math.min(1, done / file.size) }))).hex;
  } catch (failure) {
    patch(key, { state: "interrupted", error: null });
    return describeTransferFailure(failure);
  }
  if (digest !== run.session.sha256) {
    const message = `« ${file.name} » n'est pas le même fichier que celui de l'envoi interrompu.`;
    patch(key, { state: "interrupted", error: null });
    return message;
  }
  run.file = file;
  run.digest = digest;
  run.paused = false;
  patch(key, { state: "queued", error: null });
  pump();
  return null;
}

export async function restoreTransfers(): Promise<void> {
  const known = remembered();
  if (known.length === 0) {
    return;
  }
  let sessions: SessionView[];
  try {
    sessions = await request<SessionView[]>("GET", "/uploads/sessions");
  } catch {
    return;
  }
  const alive = new Set(sessions.map((session) => session.id));
  const current = prunedRemembered(remembered(), known, alive);
  writeRemembered(current);
  const tracked = new Set(get(transfers).flatMap((entry) => (entry.sessionId === null ? [] : [entry.sessionId])));
  for (const session of sessions) {
    const memory = current.find((entry) => entry.id === session.id);
    if (memory === undefined || tracked.has(session.id) || session.encrypted) {
      continue;
    }
    const target: UploadTarget | null =
      session.channel_id !== null ? { channelId: session.channel_id } : session.dm_id !== null ? { dmId: session.dm_id } : null;
    if (target === null) {
      continue;
    }
    const key = nextKey++;
    const run = newRun(null, null, true);
    run.session = session;
    run.digest = session.sha256;
    const done = session.state === "done" && session.attachment ? session.attachment : null;
    if (done !== null) {
      run.outcome = { attachment: done, sealed: null };
    }
    runs.set(key, run);
    transfers.update((list) => [
      ...list,
      {
        key,
        targetKey: targetKeyOf(target),
        target,
        guildId: memory.guildId,
        place: memory.place,
        name: session.filename,
        size: session.total_size,
        sent: done !== null ? session.total_size : session.received_bytes,
        rate: 0,
        hashed: 0,
        state: done !== null ? "done" : "interrupted",
        error: null,
        attachment: done,
        sealed: false,
        spoiler: restoredSpoiler(memory, session.spoiler, done),
        sessionId: session.id,
        claimed: false,
        held: true,
      },
    ]);
  }
}

export async function openPlace(key: number): Promise<void> {
  const entry = entryOf(key);
  if (entry === undefined) {
    return;
  }
  if ("dmId" in entry.target) {
    await selectDm(entry.target.dmId);
    return;
  }
  if (entry.guildId !== null && get(app).activeGuildId !== entry.guildId) {
    await selectGuild(entry.guildId);
  }
  await selectChannel(entry.target.channelId);
}

export function remainingSeconds(entry: Transfer): number | null {
  if (entry.rate <= 0 || entry.state !== "sending") {
    return null;
  }
  return Math.max(0, Math.round((entry.size - entry.sent) / entry.rate));
}

export function spokenDuration(seconds: number): string {
  if (seconds < 60) {
    return `${Math.max(1, seconds)} s`;
  }
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) {
    return `${minutes} min`;
  }
  const hours = Math.floor(minutes / 60);
  return minutes % 60 === 0 ? `${hours} h` : `${hours} h ${minutes % 60} min`;
}

export function percentOf(entry: Transfer): number {
  return entry.size <= 0 ? 0 : Math.min(100, Math.floor((entry.sent / entry.size) * 100));
}

export function transferStatus(entry: Transfer): string {
  const percent = `${percentOf(entry)} %`;
  switch (entry.state) {
    case "queued":
      return "En file d'attente";
    case "hashing":
      return `Préparation… ${Math.floor(entry.hashed * 100)} %`;
    case "sending": {
      const left = remainingSeconds(entry);
      const speed = entry.rate > 0 ? ` · ${formatBytes(entry.rate)}/s` : "";
      return `${percent}${speed}${left === null ? "" : ` · ${spokenDuration(left)} restantes`}`;
    }
    case "paused":
      return `En pause · ${percent}`;
    case "offline":
      return `Connexion perdue · reprise automatique à ${percent}`;
    case "completing":
      return "Vérification et finalisation…";
    case "interrupted":
      return entry.error ?? `Interrompu à ${percent} · choisissez le fichier`;
    case "failed":
      return entry.error ?? "Envoi impossible";
    case "done":
      return `${formatBytes(entry.size)} · prêt`;
  }
}

export function pausable(entry: Transfer): boolean {
  return entry.state === "queued" || entry.state === "sending" || entry.state === "offline";
}
