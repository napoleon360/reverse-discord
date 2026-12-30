import {
  API_PREFIX,
  AUDIT_REASON_MAX,
  ErrorCodes,
  RateLimits,
  hasDotSegment,
  normalizeBaseUrl,
  redactPath,
  requireSecureTransport,
  webhookSecretOf,
} from "./constants.ts";
import { BuilderError, RcordNetworkError, apiError } from "./errors.ts";
import { multipartBody } from "./files.ts";
import type { PreparedFile } from "./files.ts";

export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

export type QueryValue = string | number | boolean | undefined | null;

export interface RateLimitOptions {
  requests: number;
  windowMs: number;
  marginMs?: number;
  reserved?: number;
}

export interface RestOptions {
  baseUrl: string;
  token: string;
  fetch?: FetchLike;
  maxRetries?: number;
  userAgent?: string;
  timeoutMs?: number;
  rateLimit?: RateLimitOptions | false;
  maxRetryWaitMs?: number;
  onRateLimit?: (event: RateLimitEvent) => void;
  allowInsecure?: boolean;
}

export interface RequestOptions {
  auth?: boolean;
  query?: Record<string, QueryValue>;
  priority?: boolean;
  signal?: AbortSignal;
  retries?: number;
  reason?: string;
  files?: readonly PreparedFile[];
}

export function auditReasonHeader(reason: string | undefined): string | null {
  if (reason === undefined) {
    return null;
  }
  const trimmed = reason.trim();
  if (trimmed === "") {
    return null;
  }
  if ([...trimmed].length > AUDIT_REASON_MAX) {
    throw new BuilderError(`an audit log reason holds at most ${AUDIT_REASON_MAX} characters`);
  }
  return encodeURIComponent(trimmed);
}

export interface RateLimitEvent {
  method: string;
  path: string;
  waitMs: number;
  global: boolean;
  code: number | null;
}

const RETRY_FLOOR_MS = 500;
const RETRY_CEILING_MS = 30_000;
const IDEMPOTENT = new Set(["GET", "PUT", "PATCH", "DELETE", "HEAD"]);
const TRANSIENT = new Set([502, 503, 504]);

function seconds(value: unknown): number | null {
  if (typeof value === "number" && Number.isFinite(value) && value >= 0) {
    return value * 1000;
  }
  if (typeof value === "string" && /^\d+(\.\d+)?$/.test(value.trim())) {
    return Number(value.trim()) * 1000;
  }
  return null;
}

export function announcedWaitMs(body: unknown, header: string | null): number | null {
  const fromBody = typeof body === "object" && body !== null ? seconds((body as { retry_after?: unknown }).retry_after) : null;
  return fromBody ?? seconds(header);
}

export function retryDelayMs(attempt: number, body: unknown, header: string | null): number {
  const fallback = RETRY_FLOOR_MS * 2 ** attempt;
  return Math.min(RETRY_CEILING_MS, Math.max(RETRY_FLOOR_MS, announcedWaitMs(body, header) ?? fallback));
}

export function sleep(ms: number, signal?: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal?.aborted === true) {
      reject(signal.reason);
      return;
    }
    const timer = setTimeout(() => {
      signal?.removeEventListener("abort", aborted);
      resolve();
    }, Math.max(0, ms));
    const aborted = (): void => {
      clearTimeout(timer);
      reject(signal?.reason);
    };
    signal?.addEventListener("abort", aborted, { once: true });
  });
}

export class SlidingWindow {
  readonly limit: number;
  readonly windowMs: number;
  #stamps: number[] = [];

  constructor(limit: number, windowMs: number) {
    if (!Number.isInteger(limit) || limit < 1 || !(windowMs > 0)) {
      throw new RangeError("a rate limit needs at least one request per positive window");
    }
    this.limit = limit;
    this.windowMs = windowMs;
  }

  #prune(now: number): void {
    while (this.#stamps.length > 0 && (this.#stamps[0] as number) <= now - this.windowMs) {
      this.#stamps.shift();
    }
  }

  delayFor(now: number, limit = this.limit): number {
    this.#prune(now);
    const allowed = Math.max(1, Math.min(limit, this.limit));
    if (this.#stamps.length < allowed) {
      return 0;
    }
    const oldest = this.#stamps[this.#stamps.length - allowed] as number;
    return Math.max(0, oldest + this.windowMs - now);
  }

  record(now: number): void {
    this.#prune(now);
    this.#stamps.push(now);
  }

  get used(): number {
    return this.#stamps.length;
  }
}

function joinQuery(target: URL, query: Record<string, QueryValue>): void {
  for (const [key, value] of Object.entries(query)) {
    if (value !== undefined && value !== null) {
      target.searchParams.set(key, String(value));
    }
  }
}

export class RestClient {
  readonly baseUrl: string;
  readonly apiBase: string;
  #token: string;
  #fetch: FetchLike;
  #maxRetries: number;
  #userAgent: string;
  #timeoutMs: number;
  #maxRetryWaitMs: number;
  #window: SlidingWindow | null;
  #reserved: number;
  #blockedUntil = 0;
  #queue: Promise<void> = Promise.resolve();
  #onRateLimit: ((event: RateLimitEvent) => void) | undefined;

  constructor(options: RestOptions) {
    this.baseUrl = normalizeBaseUrl(options.baseUrl);
    requireSecureTransport(this.baseUrl, options.allowInsecure === true);
    this.apiBase = `${this.baseUrl}${API_PREFIX}`;
    this.#token = options.token;
    this.#fetch = options.fetch ?? ((input, init) => fetch(input, init));
    this.#maxRetries = options.maxRetries ?? 3;
    this.#userAgent = options.userAgent ?? "rcord-bot-ts/0.3";
    this.#timeoutMs = options.timeoutMs ?? 15_000;
    this.#maxRetryWaitMs = options.maxRetryWaitMs ?? 60_000;
    this.#onRateLimit = options.onRateLimit;
    const limit = options.rateLimit ?? { requests: RateLimits.BOT_REST_REQUESTS, windowMs: RateLimits.BOT_REST_WINDOW_MS, marginMs: 250 };
    this.#window = limit === false ? null : new SlidingWindow(limit.requests, limit.windowMs + (limit.marginMs ?? 0));
    this.#reserved = limit === false ? 0 : Math.max(0, Math.min(limit.reserved ?? Math.floor(limit.requests / 5), limit.requests - 1));
  }

  get blockedForMs(): number {
    return Math.max(0, this.#blockedUntil - performance.now());
  }

  get used(): number {
    return this.#window?.used ?? 0;
  }

  url(path: string, query?: Record<string, QueryValue>): string {
    if (hasDotSegment(path)) {
      throw new TypeError(`${redactPath(path)} holds a "." or ".." segment and would reach another route`);
    }
    const target = new URL(`${this.apiBase}${path.startsWith("/") ? path : `/${path}`}`);
    joinQuery(target, query ?? {});
    return target.toString();
  }

  #admit(priority: boolean, signal?: AbortSignal): Promise<void> {
    const run = async (): Promise<void> => {
      for (;;) {
        const now = performance.now();
        const blocked = this.#blockedUntil - now;
        const windowed = this.#window === null ? 0 : this.#window.delayFor(now, priority ? this.#window.limit : this.#window.limit - this.#reserved);
        const wait = Math.max(blocked, windowed);
        if (wait <= 0) {
          this.#window?.record(now);
          return;
        }
        await sleep(wait, signal);
      }
    };
    if (priority) {
      return run();
    }
    const turn = this.#queue.then(run);
    this.#queue = turn.catch(() => undefined);
    return turn;
  }

  #block(waitMs: number): void {
    this.#blockedUntil = Math.max(this.#blockedUntil, performance.now() + waitMs);
  }

  async request<T>(method: string, path: string, body?: unknown, options: RequestOptions = {}): Promise<T> {
    const headers: Record<string, string> = { "User-Agent": this.#userAgent, Accept: "application/json" };
    if (options.auth !== false) {
      headers.Authorization = `Bot ${this.#token}`;
    }
    const files = options.files ?? [];
    const multipart = files.length > 0;
    if (body !== undefined && !multipart) {
      headers["Content-Type"] = "application/json";
    }
    const reason = auditReasonHeader(options.reason);
    if (reason !== null) {
      headers["X-Audit-Log-Reason"] = reason;
    }
    const target = this.url(path, options.query);
    const retries = options.retries ?? this.#maxRetries;
    const idempotent = IDEMPOTENT.has(method);
    const shown = redactPath(path);
    const secret = webhookSecretOf(path);
    const details = { method, path: shown };
    for (let attempt = 0; ; attempt += 1) {
      await this.#admit(options.priority === true, options.signal);
      const timeout = AbortSignal.timeout(this.#timeoutMs);
      const init: RequestInit = {
        method,
        headers,
        redirect: "error",
        signal: options.signal === undefined ? timeout : AbortSignal.any([options.signal, timeout]),
      };
      if (multipart) {
        init.body = multipartBody(body ?? {}, files);
      } else if (body !== undefined) {
        init.body = JSON.stringify(body);
      }
      let response: Response;
      let text: string;
      try {
        response = await this.#fetch(target, init);
        text = await response.text();
      } catch (error) {
        if (options.signal?.aborted === true) {
          throw options.signal.reason;
        }
        if (idempotent && attempt < retries) {
          await sleep(retryDelayMs(attempt, null, null), options.signal);
          continue;
        }
        throw new RcordNetworkError(method, shown, timeout.aborted, error, secret);
      }
      let parsed: unknown = text;
      if (text !== "" && (response.headers.get("content-type") ?? "").includes("json")) {
        try {
          parsed = JSON.parse(text);
        } catch {
          parsed = text;
        }
      }
      if (response.status === 429) {
        const detail = typeof parsed === "object" && parsed !== null ? (parsed as { code?: unknown }) : {};
        const code = typeof detail.code === "number" ? detail.code : null;
        const announced = announcedWaitMs(parsed, response.headers.get("retry-after"));
        const windowed = this.#window === null ? 0 : this.#window.delayFor(performance.now());
        const wait = Math.max(RETRY_FLOOR_MS, announced ?? Math.max(windowed, RETRY_FLOOR_MS * 2 ** attempt));
        const global = code !== ErrorCodes.SLOWMODE && code !== ErrorCodes.DELETIONS_PACED;
        if (global) {
          this.#block(wait);
        }
        this.#onRateLimit?.({ method, path: shown, waitMs: wait, global, code });
        if (attempt < retries && wait <= this.#maxRetryWaitMs) {
          if (!global) {
            await sleep(wait, options.signal);
          }
          continue;
        }
        const message = typeof (parsed as { message?: unknown })?.message === "string" ? (parsed as { message: string }).message : "rate limited";
        throw apiError(429, code, message, wait, { ...details, body: parsed });
      }
      if (TRANSIENT.has(response.status) && idempotent && attempt < retries) {
        await sleep(retryDelayMs(attempt, parsed, response.headers.get("retry-after")), options.signal);
        continue;
      }
      if (!response.ok) {
        const detail = typeof parsed === "object" && parsed !== null ? (parsed as { code?: unknown; message?: unknown }) : {};
        const code = typeof detail.code === "number" ? detail.code : null;
        const message = typeof detail.message === "string" ? detail.message : `HTTP ${response.status}`;
        throw apiError(response.status, code, message, null, { ...details, body: parsed });
      }
      return parsed as T;
    }
  }

  get<T>(path: string, options?: RequestOptions): Promise<T> {
    return this.request<T>("GET", path, undefined, options);
  }

  post<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
    return this.request<T>("POST", path, body ?? {}, options);
  }

  put<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
    return this.request<T>("PUT", path, body ?? {}, options);
  }

  patch<T>(path: string, body?: unknown, options?: RequestOptions): Promise<T> {
    return this.request<T>("PATCH", path, body ?? {}, options);
  }

  delete<T>(path: string, options?: RequestOptions): Promise<T> {
    return this.request<T>("DELETE", path, undefined, options);
  }
}
