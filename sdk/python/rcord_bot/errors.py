from __future__ import annotations

from typing import Literal

from .error_codes import ErrorCodes, error_code_name, explain_error_code


def _describe(code: int | None, server_message: str, method: str | None, path: str | None) -> str:
    explained = explain_error_code(code)
    name = error_code_name(code)
    route = f" on {method} {path}" if method is not None and path is not None else ""
    tag = "" if code is None else f" [{code}{'' if name is None else ' ' + name}]"
    if explained is None:
        return f"{server_message}{tag}{route}"
    extra = "" if not server_message or explained.lower() == server_message.lower() else f" (server: {server_message})"
    return f"{explained}{tag}{route}{extra}"


class RcordApiError(Exception):
    def __init__(
        self,
        status: int,
        code: int | None,
        message: str,
        retry_after: float | None = None,
        *,
        method: str | None = None,
        path: str | None = None,
        body: object = None,
    ) -> None:
        super().__init__(_describe(code, message, method, path))
        self.status = status
        self.code = code
        self.code_name = error_code_name(code)
        self.server_message = message
        self.message = message
        self.retry_after = retry_after
        self.method = method
        self.path = path
        self.body = body

    @property
    def is_rate_limit(self) -> bool:
        return self.status == 429

    @property
    def is_not_found(self) -> bool:
        return self.status == 404

    @property
    def is_forbidden(self) -> bool:
        return self.status == 403


class BadRequestError(RcordApiError):
    pass


class UnauthorizedError(RcordApiError):
    pass


class ForbiddenError(RcordApiError):
    pass


class NotFoundError(RcordApiError):
    pass


class PayloadTooLargeError(RcordApiError):
    pass


class RateLimitError(RcordApiError):
    pass


class ServerError(RcordApiError):
    pass


class SlowmodeError(RateLimitError):
    pass


class VoiceChannelFullError(ForbiddenError):
    pass


class BotTimedOutError(ForbiddenError):
    pass


class ApplicationOfflineError(BadRequestError):
    pass


class CommandLimitError(BadRequestError):
    pass


class ContextMenuLimitError(BadRequestError):
    pass


class InteractionAnsweredError(BadRequestError):
    pass


class FollowUpLimitError(BadRequestError):
    pass


class ModalInvalidError(BadRequestError):
    pass


class EmbedAttachmentError(BadRequestError):
    pass


class FilesLimitError(BadRequestError):
    pass


class EphemeralFilesError(BadRequestError):
    pass


class DirectMessageError(ForbiddenError):
    pass


class DmNoSharedGuildError(DirectMessageError):
    pass


class DmBlockedError(DirectMessageError):
    pass


class DmClosedError(DirectMessageError):
    pass


class BotPeerRefusedError(DirectMessageError):
    pass


class OverwriteError(ForbiddenError):
    pass


class OverwriteNotHeldError(OverwriteError):
    pass


class OverwriteManageRolesError(OverwriteError):
    pass


class OverwriteRoleAboveError(OverwriteError):
    pass


class ManagedRoleError(BadRequestError):
    pass


_BY_CODE: dict[int, type[RcordApiError]] = {
    ErrorCodes.SLOWMODE: SlowmodeError,
    ErrorCodes.VOICE_CHANNEL_FULL: VoiceChannelFullError,
    ErrorCodes.TIMED_OUT: BotTimedOutError,
    ErrorCodes.APPLICATION_OFFLINE: ApplicationOfflineError,
    ErrorCodes.COMMAND_LIMIT: CommandLimitError,
    ErrorCodes.CONTEXT_COMMAND_LIMIT: ContextMenuLimitError,
    ErrorCodes.INTERACTION_ANSWERED: InteractionAnsweredError,
    ErrorCodes.FOLLOWUP_LIMIT: FollowUpLimitError,
    ErrorCodes.MODAL_INVALID: ModalInvalidError,
    ErrorCodes.EMBED_FILE_TYPE: EmbedAttachmentError,
    ErrorCodes.FILES_LIMIT: FilesLimitError,
    ErrorCodes.EPHEMERAL_FILES: EphemeralFilesError,
    ErrorCodes.BOT_DM_NO_SHARED_GUILD: DmNoSharedGuildError,
    ErrorCodes.BOT_DM_BLOCKED: DmBlockedError,
    ErrorCodes.BOT_DM_CLOSED: DmClosedError,
    ErrorCodes.BOT_PEER_REFUSED: BotPeerRefusedError,
    ErrorCodes.OVERWRITE_NOT_HELD: OverwriteNotHeldError,
    ErrorCodes.OVERWRITE_MANAGE_ROLES: OverwriteManageRolesError,
    ErrorCodes.OVERWRITE_ROLE_ABOVE: OverwriteRoleAboveError,
    ErrorCodes.MANAGED_ROLE: ManagedRoleError,
}

_BY_STATUS: dict[int, type[RcordApiError]] = {
    400: BadRequestError,
    401: UnauthorizedError,
    403: ForbiddenError,
    404: NotFoundError,
    413: PayloadTooLargeError,
    429: RateLimitError,
}


def api_error(
    status: int,
    code: int | None,
    message: str,
    retry_after: float | None = None,
    *,
    method: str | None = None,
    path: str | None = None,
    body: object = None,
) -> RcordApiError:
    chosen = (None if code is None else _BY_CODE.get(code)) or _BY_STATUS.get(status) or (ServerError if status >= 500 else RcordApiError)
    return chosen(status, code, message, retry_after, method=method, path=path, body=body)


def ephemeral_files_refusal(where: str) -> EphemeralFilesError:
    return EphemeralFilesError(400, ErrorCodes.EPHEMERAL_FILES, f"{where}: send the files in a public message or a non-ephemeral follow-up")


InteractionPhase = Literal["response", "token"]


class InteractionExpiredError(Exception):
    def __init__(self, interaction_id: str, phase: InteractionPhase, age: float, limit: float) -> None:
        seconds = round(age, 1)
        if phase == "response":
            text = f"interaction {interaction_id} can no longer be answered: the first response is due within {limit:g} s and {seconds} s have passed (defer earlier or use auto_defer)"
        else:
            text = f"the token of interaction {interaction_id} expired: follow-ups and edits work for {limit / 60:g} minutes and {seconds} s have passed (post in the channel instead)"
        super().__init__(text)
        self.interaction_id = interaction_id
        self.phase: InteractionPhase = phase
        self.age = age


class RcordNetworkError(Exception):
    def __init__(self, method: str, path: str, timed_out: bool, cause: BaseException, secret: str | None = None) -> None:
        reason = str(cause) if not secret else str(cause).replace(secret, "***")
        detail = "timed out" if timed_out else f"failed: {reason}"
        super().__init__(f"{method} {path} {detail}")
        self.method = method
        self.path = path
        self.timed_out = timed_out
        self.__cause__ = cause


class GatewayFatalError(Exception):
    def __init__(self, message: str, close_code: int | None = None) -> None:
        super().__init__(message)
        self.close_code = close_code


class HandshakeRefused(ConnectionError):
    def __init__(self, status: int, line: str) -> None:
        super().__init__(f"the gateway refused the upgrade: {line}")
        self.status = status


class WebSocketClosed(Exception):
    def __init__(self, code: int, reason: str = "") -> None:
        super().__init__(f"websocket closed with {code} {reason}".strip())
        self.code = code
        self.reason = reason


class VoiceError(Exception):
    def __init__(self, message: str, code: int | None = None, terminal: bool = False) -> None:
        super().__init__(message)
        self.code = code
        self.terminal = terminal


class BuilderError(ValueError):
    pass
