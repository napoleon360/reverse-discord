import { hookModules } from "./modules.ts";

export type Leaving = { method: string; path: string; text: string; sealed: boolean };

type WorkerListener = (event: { data: unknown }) => void;

const ROOT = "https://rcord.test/api/v1";
const MARK = "temoin";

export const wire: Leaving[] = [];
export const uploads: { form: FormData; bytes: Uint8Array }[] = [];
export const pieces: Uint8Array[] = [];
export const during: { sent: (path: string) => void } = { sent: () => undefined };

let attachments = 7_000;

export function witness(bytes: number, name = `${MARK}-nom.png`, type = "image/png"): File {
  const block = new TextEncoder().encode(`${MARK} `.repeat(512));
  const parts = Array.from({ length: Math.ceil(bytes / block.length) }, () => block);
  return new File([new Blob(parts).slice(0, bytes)], name, { type });
}

export const TEXT = `${MARK} texte`;

function readable(bytes: Uint8Array): string {
  return new TextDecoder("latin1").decode(bytes.subarray(0, 4_096));
}

export function clear(): string[] {
  return wire.filter((entry) => entry.text.includes(MARK)).map((entry) => `${entry.method} ${entry.path}`);
}

export function sentTo(part: string): number {
  return wire.filter((entry) => entry.method !== "GET" && entry.path.includes(part)).length;
}

export class WireRequest {
  readonly upload: { onprogress: unknown } = { onprogress: null };
  status = 0;
  responseText = "";
  onload: () => void = () => undefined;
  onabort: () => void = () => undefined;
  onerror: () => void = () => undefined;
  private method = "";
  private path = "";
  private state: "idle" | "sent" | "over" = "idle";

  open(method: string, url: string): void {
    this.method = method;
    this.path = url.replace(ROOT, "");
  }

  setRequestHeader(): void {
    this.status = 0;
  }

  abort(): void {
    if (this.state === "sent") {
      this.state = "over";
      this.onabort();
    }
  }

  send(body: FormData | Blob | ArrayBuffer): void {
    this.state = "sent";
    void this.leave(body);
  }

  private async leave(body: FormData | Blob | ArrayBuffer): Promise<void> {
    let text = "";
    let sealed = false;
    if (body instanceof FormData) {
      const file = body.get("file") as File;
      const bytes = new Uint8Array(await file.arrayBuffer());
      sealed = body.get("encrypted") === "true";
      text = [...body].map(([name, value]) => (typeof value === "string" ? `${name}=${value}` : `${name}=${value.name}`)).join(" ") + readable(bytes);
      uploads.push({ form: body, bytes });
    } else {
      const bytes = new Uint8Array(body instanceof Blob ? await body.arrayBuffer() : body);
      text = readable(bytes);
      pieces.push(bytes);
    }
    wire.push({ method: this.method, path: this.path, text, sealed });
    during.sent(this.path);
    if (this.state !== "sent") {
      return;
    }
    this.state = "over";
    this.status = 200;
    attachments += 1;
    this.responseText = JSON.stringify({ id: String(attachments), filename: sealed ? "encrypted.bin" : "fichier", content_type: "image/png", size_bytes: 20, ...(sealed ? { encrypted: true } : {}) });
    this.onload();
  }
}

let opened = false;

export async function openWire(): Promise<void> {
  Object.defineProperty(globalThis, "XMLHttpRequest", { configurable: true, value: WireRequest });
  if (opened) {
    return;
  }
  opened = true;
  const target = globalThis as unknown as Record<string, unknown>;
  hookModules();
  let work: WorkerListener = () => undefined;
  const listen = target.addEventListener;
  target.addEventListener = (_: string, listener: WorkerListener) => {
    work = listener;
  };
  await import("../../src/lib/transferWorker.ts");
  target.addEventListener = listen;
  class InlineWorker {
    onmessage: WorkerListener = () => undefined;

    postMessage(data: unknown): void {
      target.postMessage = (reply: unknown) => this.onmessage({ data: reply });
      work({ data });
    }
  }
  Object.defineProperty(globalThis, "Worker", { configurable: true, value: InlineWorker });
}

export function noteFetch(method: string, path: string, body: Record<string, unknown>): void {
  wire.push({ method, path, text: JSON.stringify(body), sealed: body.encrypted !== undefined && body.encrypted !== false });
}

export function nextAttachment(): string {
  attachments += 1;
  return String(attachments);
}
