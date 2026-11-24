export class RcordApiError extends Error {
  readonly status: number;
  readonly code: number | null;
  readonly retryAfterMs: number | null;

  constructor(status: number, code: number | null, message: string, retryAfterMs: number | null = null) {
    super(message);
    this.name = "RcordApiError";
    this.status = status;
    this.code = code;
    this.retryAfterMs = retryAfterMs;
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
