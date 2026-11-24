class RcordApiError(Exception):
    def __init__(self, status: int, code: int | None, message: str, retry_after: float | None = None):
        super().__init__(message)
        self.status = status
        self.code = code
        self.message = message
        self.retry_after = retry_after


class GatewayFatalError(Exception):
    def __init__(self, message: str, close_code: int | None = None):
        super().__init__(message)
        self.close_code = close_code


class HandshakeRefused(ConnectionError):
    def __init__(self, status: int, line: str):
        super().__init__(f"the gateway refused the upgrade: {line}")
        self.status = status


class WebSocketClosed(Exception):
    def __init__(self, code: int, reason: str = ""):
        super().__init__(f"websocket closed with {code} {reason}".strip())
        self.code = code
        self.reason = reason
