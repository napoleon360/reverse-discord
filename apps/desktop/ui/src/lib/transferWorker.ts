import { SealedWriter, Sha256, sealedDigest, toHex } from "./chunkCrypto";
import type { SealPlan } from "./chunkCrypto";

export type WorkerJob =
  | { kind: "hash"; id: number; file: Blob; plan: SealPlan | null }
  | { kind: "seal"; id: number; file: Blob; plan: SealPlan; start: number; end: number };

export type WorkerReply =
  | { kind: "progress"; id: number; done: number }
  | { kind: "hashed"; id: number; hex: string; length: number }
  | { kind: "sealed"; id: number; bytes: ArrayBuffer }
  | { kind: "failed"; id: number; message: string };

const STEP = 4 * 1024 * 1024;

function reply(message: WorkerReply, transfer: Transferable[] = []): void {
  (globalThis as unknown as { postMessage: (message: WorkerReply, transfer: Transferable[]) => void }).postMessage(message, transfer);
}

function reader(file: Blob) {
  return async (start: number, end: number): Promise<Uint8Array<ArrayBuffer>> => new Uint8Array(await file.slice(start, end).arrayBuffer());
}

async function hash(job: Extract<WorkerJob, { kind: "hash" }>): Promise<void> {
  if (job.plan !== null) {
    const writer = new SealedWriter(job.plan);
    const digest = await sealedDigest(writer, reader(job.file), STEP, (done) => reply({ kind: "progress", id: job.id, done }));
    reply({ kind: "hashed", id: job.id, hex: toHex(digest), length: writer.length });
    return;
  }
  const hasher = new Sha256();
  const read = reader(job.file);
  for (let start = 0; start < job.file.size; start += STEP) {
    hasher.update(await read(start, Math.min(job.file.size, start + STEP)));
    reply({ kind: "progress", id: job.id, done: Math.min(job.file.size, start + STEP) });
  }
  reply({ kind: "hashed", id: job.id, hex: toHex(hasher.digest()), length: job.file.size });
}

async function seal(job: Extract<WorkerJob, { kind: "seal" }>): Promise<void> {
  const bytes = await new SealedWriter(job.plan).range(reader(job.file), job.start, job.end);
  reply({ kind: "sealed", id: job.id, bytes: bytes.buffer }, [bytes.buffer]);
}

addEventListener("message", (event: MessageEvent<WorkerJob>) => {
  const job = event.data;
  const work = job.kind === "hash" ? hash(job) : seal(job);
  work.catch((failure: unknown) => {
    reply({ kind: "failed", id: job.id, message: failure instanceof Error ? failure.message : "Préparation impossible" });
  });
});
