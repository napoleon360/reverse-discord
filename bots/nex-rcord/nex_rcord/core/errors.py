from __future__ import annotations


class NexError(Exception):
    def __init__(self, key: str, **values: object) -> None:
        super().__init__(key)
        self.key = key
        self.values: dict[str, object] = dict(values)


class InvalidArgument(NexError):
    pass


class NotFound(NexError):
    pass


class HierarchyError(NexError):
    pass


class ConfigurationMissing(NexError):
    pass


class MissingPermissions(NexError):
    def __init__(self, bits: int, *, for_bot: bool, channel: bool = False) -> None:
        super().__init__("errors.bot_missing_permissions" if for_bot else "errors.missing_permissions")
        self.bits = bits
        self.for_bot = for_bot
        self.channel = channel


class CooldownActive(NexError):
    def __init__(self, seconds: int) -> None:
        super().__init__("errors.cooldown", seconds=seconds)
        self.seconds = seconds


class UsageError(NexError):
    def __init__(self, usage: str) -> None:
        super().__init__("errors.usage", usage=usage)
        self.usage = usage


class ServiceUnavailable(NexError):
    pass
