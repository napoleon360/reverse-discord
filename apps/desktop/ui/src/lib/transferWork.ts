import type { SealPlan } from "./chunkCrypto";
import type { WorkerJob, WorkerReply } from "./transferWorker";

let worker: Worker | null = null;
let nextJob = 1;
const jobs = new Map<number, { resolve: (reply: WorkerReply) => void; progress?: (done: number) => void }>();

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

export async function digestOf(file: Blob, plan: SealPlan | null, progress: (done: number) => void): Promise<{ hex: string; length: number }> {
  const reply = await delegate({ kind: "hash", id: nextJob++, file, plan }, progress);
  if (reply.kind !== "hashed") {
    throw new Error(reply.kind === "failed" ? reply.message : "Préparation impossible");
  }
  return { hex: reply.hex, length: reply.length };
}

export async function sealedPiece(file: Blob, plan: SealPlan, start: number, end: number): Promise<ArrayBuffer> {
  const reply = await delegate({ kind: "seal", id: nextJob++, file, plan, start, end });
  if (reply.kind !== "sealed") {
    throw new Error(reply.kind === "failed" ? reply.message : "Chiffrement impossible");
  }
  return reply.bytes;
}
