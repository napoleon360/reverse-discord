from __future__ import annotations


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
        super().__init__(message)
        self.status = status
        self.code = code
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
