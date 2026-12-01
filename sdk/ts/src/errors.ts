export interface RequestDetails {
  method?: string;
  path?: string;
  body?: unknown;
}

export class RcordApiError extends Error {
  readonly status: number;
  readonly code: number | null;
  readonly retryAfterMs: number | null;
  readonly method: string | null;
  readonly path: string | null;
  readonly body: unknown;

  constructor(status: number, code: number | null, message: string, retryAfterMs: number | null = null, details: RequestDetails = {}) {
    super(message);
    this.name = "RcordApiError";
    this.status = status;
    this.code = code;
    this.retryAfterMs = retryAfterMs;
    this.method = details.method ?? null;
    this.path = details.path ?? null;
    this.body = details.body;
  }

  get isRateLimit(): boolean {
    return this.status === 429;
  }

  get isNotFound(): boolean {
    return this.status === 404;
  }

  get isForbidden(): boolean {
    return this.status === 403;
  }
}

export class RcordNetworkError extends Error {
  readonly method: string;
  readonly path: string;
  readonly timedOut: boolean;

  constructor(method: string, path: string, timedOut: boolean, cause: unknown, secret: string | null = null) {
    const reason = secret === null || secret === "" ? String(cause) : String(cause).split(secret).join("***");
    super(timedOut ? `${method} ${path} timed out` : `${method} ${path} failed: ${reason}`, { cause });
    this.name = "RcordNetworkError";
    this.method = method;
    this.path = path;
    this.timedOut = timedOut;
  }
}

export class GatewayFatalError extends Error {
  readonly closeCode: number | null;

  constructor(message: string, closeCode: number | null) {
    super(message);
    this.name = "GatewayFatalError";
    this.closeCode = closeCode;
  }
}

export class VoiceError extends Error {
  readonly code: number | null;
  readonly terminal: boolean;

  constructor(message: string, code: number | null = null, terminal = false) {
    super(message);
    this.name = "VoiceError";
    this.code = code;
    this.terminal = terminal;
  }
}

export class BuilderError extends RangeError {
  constructor(message: string) {
    super(message);
    this.name = "BuilderError";
  }
}
