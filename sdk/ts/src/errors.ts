import { ErrorCodes, errorCodeName, explainErrorCode } from "./errorCodes.ts";
import type { ErrorCodeName } from "./errorCodes.ts";

export interface RequestDetails {
  method?: string;
  path?: string;
  body?: unknown;
}

function describe(code: number | null, serverMessage: string, details: RequestDetails): string {
  const explained = explainErrorCode(code);
  const name = errorCodeName(code);
  const route = details.method !== undefined && details.path !== undefined ? ` on ${details.method} ${details.path}` : "";
  const tag = code === null ? "" : ` [${code}${name === null ? "" : ` ${name}`}]`;
  if (explained === null) {
    return `${serverMessage}${tag}${route}`;
  }
  const extra = serverMessage === "" || explained.toLowerCase() === serverMessage.toLowerCase() ? "" : ` (server: ${serverMessage})`;
  return `${explained}${tag}${route}${extra}`;
}

export class RcordApiError extends Error {
  readonly status: number;
  readonly code: number | null;
  readonly codeName: ErrorCodeName | null;
  readonly serverMessage: string;
  readonly retryAfterMs: number | null;
  readonly method: string | null;
  readonly path: string | null;
  readonly body: unknown;

  constructor(status: number, code: number | null, message: string, retryAfterMs: number | null = null, details: RequestDetails = {}) {
    super(describe(code, message, details));
    this.name = new.target.name;
    this.status = status;
    this.code = code;
    this.codeName = errorCodeName(code);
    this.serverMessage = message;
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

export class BadRequestError extends RcordApiError {}
export class UnauthorizedError extends RcordApiError {}
export class ForbiddenError extends RcordApiError {}
export class NotFoundError extends RcordApiError {}
export class PayloadTooLargeError extends RcordApiError {}
export class RateLimitError extends RcordApiError {}
export class ServerError extends RcordApiError {}

export class SlowmodeError extends RateLimitError {}
export class VoiceChannelFullError extends ForbiddenError {}
export class BotTimedOutError extends ForbiddenError {}
export class ApplicationOfflineError extends BadRequestError {}
export class CommandLimitError extends BadRequestError {}
export class ContextMenuLimitError extends BadRequestError {}
export class InteractionAnsweredError extends BadRequestError {}
export class FollowUpLimitError extends BadRequestError {}
export class ModalInvalidError extends BadRequestError {}
export class EmbedAttachmentError extends BadRequestError {}
export class FilesLimitError extends BadRequestError {}
export class EphemeralFilesError extends BadRequestError {}
export class DirectMessageError extends ForbiddenError {}
export class DmNoSharedGuildError extends DirectMessageError {}
export class DmBlockedError extends DirectMessageError {}
export class DmClosedError extends DirectMessageError {}
export class BotPeerRefusedError extends DirectMessageError {}
export class OverwriteError extends ForbiddenError {}
export class OverwriteNotHeldError extends OverwriteError {}
export class OverwriteManageRolesError extends OverwriteError {}
export class OverwriteRoleAboveError extends OverwriteError {}
export class ManagedRoleError extends BadRequestError {}

type ApiErrorClass = new (status: number, code: number | null, message: string, retryAfterMs?: number | null, details?: RequestDetails) => RcordApiError;

const BY_CODE: ReadonlyMap<number, ApiErrorClass> = new Map<number, ApiErrorClass>([
  [ErrorCodes.SLOWMODE, SlowmodeError],
  [ErrorCodes.VOICE_CHANNEL_FULL, VoiceChannelFullError],
  [ErrorCodes.TIMED_OUT, BotTimedOutError],
  [ErrorCodes.APPLICATION_OFFLINE, ApplicationOfflineError],
  [ErrorCodes.COMMAND_LIMIT, CommandLimitError],
  [ErrorCodes.CONTEXT_COMMAND_LIMIT, ContextMenuLimitError],
  [ErrorCodes.INTERACTION_ANSWERED, InteractionAnsweredError],
  [ErrorCodes.FOLLOWUP_LIMIT, FollowUpLimitError],
  [ErrorCodes.MODAL_INVALID, ModalInvalidError],
  [ErrorCodes.EMBED_FILE_TYPE, EmbedAttachmentError],
  [ErrorCodes.FILES_LIMIT, FilesLimitError],
  [ErrorCodes.EPHEMERAL_FILES, EphemeralFilesError],
  [ErrorCodes.BOT_DM_NO_SHARED_GUILD, DmNoSharedGuildError],
  [ErrorCodes.BOT_DM_BLOCKED, DmBlockedError],
  [ErrorCodes.BOT_DM_CLOSED, DmClosedError],
  [ErrorCodes.BOT_PEER_REFUSED, BotPeerRefusedError],
  [ErrorCodes.OVERWRITE_NOT_HELD, OverwriteNotHeldError],
  [ErrorCodes.OVERWRITE_MANAGE_ROLES, OverwriteManageRolesError],
  [ErrorCodes.OVERWRITE_ROLE_ABOVE, OverwriteRoleAboveError],
  [ErrorCodes.MANAGED_ROLE, ManagedRoleError],
]);

function byStatus(status: number): ApiErrorClass {
  if (status === 400) {
    return BadRequestError;
  }
  if (status === 401) {
    return UnauthorizedError;
  }
  if (status === 403) {
    return ForbiddenError;
  }
  if (status === 404) {
    return NotFoundError;
  }
  if (status === 413) {
    return PayloadTooLargeError;
  }
  if (status === 429) {
    return RateLimitError;
  }
  if (status >= 500) {
    return ServerError;
  }
  return RcordApiError;
}

export function apiError(status: number, code: number | null, message: string, retryAfterMs: number | null = null, details: RequestDetails = {}): RcordApiError {
  const chosen = (code === null ? undefined : BY_CODE.get(code)) ?? byStatus(status);
  return new chosen(status, code, message, retryAfterMs, details);
}

export function ephemeralFilesRefusal(where: string): EphemeralFilesError {
  return new EphemeralFilesError(400, ErrorCodes.EPHEMERAL_FILES, `${where}: send the files in a public message or a non-ephemeral follow-up`);
}

export type InteractionPhase = "response" | "token";

export class InteractionExpiredError extends Error {
  readonly interactionId: string;
  readonly phase: InteractionPhase;
  readonly ageMs: number;

  constructor(interactionId: string, phase: InteractionPhase, ageMs: number, limitMs: number, cause?: unknown) {
    const seconds = Math.round(ageMs / 100) / 10;
    super(
      phase === "response"
        ? `interaction ${interactionId} can no longer be answered: the first response is due within ${limitMs / 1000} s and ${seconds} s have passed (defer earlier or use autoDefer)`
        : `the token of interaction ${interactionId} expired: follow-ups and edits work for ${limitMs / 60_000} minutes and ${seconds} s have passed (post in the channel instead)`,
      cause === undefined ? undefined : { cause },
    );
    this.name = "InteractionExpiredError";
    this.interactionId = interactionId;
    this.phase = phase;
    this.ageMs = ageMs;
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
