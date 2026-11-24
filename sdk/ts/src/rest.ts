import { API_PREFIX, normalizeBaseUrl } from "./constants.ts";
import { RcordApiError } from "./errors.ts";

export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

export interface RestOptions {
  baseUrl: string;
  token: string;
  fetch?: FetchLike;
  maxRetries?: number;
  userAgent?: string;
}

export interface RequestOptions {
  auth?: boolean;
  query?: Record<string, string | undefined>;
}

const RETRY_FLOOR_MS = 500;
const RETRY_CEILING_MS = 30_000;

export function retryDelayMs(attempt: number, body: unknown, header: string | null): number {
  const fromBody =
    typeof body === "object" && body !== null && typeof (body as { retry_after?: unknown }).retry_after === "number"
      ? (body as { retry_after: number }).retry_after * 1000
      : null;
  const fromHeader = header !== null && /^\d+(\.\d+)?$/.test(header.trim()) ? Number(header) * 1000 : null;
  const fallback = RETRY_FLOOR_MS * 2 ** attempt;
  return Math.min(RETRY_CEILING_MS, Math.max(RETRY_FLOOR_MS, fromBody ?? fromHeader ?? fallback));
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export class RestClient {
  readonly baseUrl: string;
  readonly apiBase: string;
  #token: string;
  #fetch: FetchLike;
  #maxRetries: number;
  #userAgent: string;

  constructor(options: RestOptions) {
    this.baseUrl = normalizeBaseUrl(options.baseUrl);
    this.apiBase = `${this.baseUrl}${API_PREFIX}`;
    this.#token = options.token;
    this.#fetch = options.fetch ?? ((input, init) => fetch(input, init));
    this.#maxRetries = options.maxRetries ?? 3;
    this.#userAgent = options.userAgent ?? "rcord-bot-ts/0.1";
  }

  url(path: string, query?: Record<string, string | undefined>): string {
    const target = new URL(`${this.apiBase}${path.startsWith("/") ? path : `/${path}`}`);
    for (const [key, value] of Object.entries(query ?? {})) {
      if (value !== undefined) {
        target.searchParams.set(key, value);
      }
    }
    return target.toString();
  }

  async request<T>(method: string, path: string, body?: unknown, options: RequestOptions = {}): Promise<T> {
    const headers: Record<string, string> = { "User-Agent": this.#userAgent, Accept: "application/json" };
    if (options.auth !== false) {
      headers.Authorization = `Bot ${this.#token}`;
    }
    if (body !== undefined) {
      headers["Content-Type"] = "application/json";
    }
    const target = this.url(path, options.query);
    for (let attempt = 0; ; attempt += 1) {
      const init: RequestInit = { method, headers };
      if (body !== undefined) {
        init.body = JSON.stringify(body);
      }
      const response = await this.#fetch(target, init);
      const text = await response.text();
      let parsed: unknown = text;
      if (text !== "" && (response.headers.get("content-type") ?? "").includes("json")) {
        parsed = JSON.parse(text);
      }
      if (response.status === 429 && attempt < this.#maxRetries) {
        await sleep(retryDelayMs(attempt, parsed, response.headers.get("retry-after")));
        continue;
      }
      if (!response.ok) {
        const detail = typeof parsed === "object" && parsed !== null ? (parsed as { code?: unknown; message?: unknown }) : {};
        const code = typeof detail.code === "number" ? detail.code : null;
        const message = typeof detail.message === "string" ? detail.message : `HTTP ${response.status}`;
        const wait = response.status === 429 ? retryDelayMs(attempt, parsed, response.headers.get("retry-after")) : null;
        throw new RcordApiError(response.status, code, message, wait);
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
