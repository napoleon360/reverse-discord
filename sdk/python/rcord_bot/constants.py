from urllib.parse import urlsplit, urlunsplit


class Intents:
    GUILDS = 1 << 0
    GUILD_MEMBERS = 1 << 1
    GUILD_VOICE_STATES = 1 << 7
    GUILD_MESSAGES = 1 << 9
    GUILD_REACTIONS = 1 << 10
    DIRECT_MESSAGES = 1 << 12
    MESSAGE_CONTENT = 1 << 15


DEFAULT_INTENTS = Intents.GUILDS | Intents.GUILD_MESSAGES


class Opcode:
    DISPATCH = 0
    HEARTBEAT = 1
    IDENTIFY = 2
    PRESENCE_UPDATE = 3
    RESUME = 6
    RECONNECT = 7
    INVALID_SESSION = 9
    HELLO = 10
    HEARTBEAT_ACK = 11


class CloseCode:
    RATE_LIMITED = 4008
    HEARTBEAT_TIMEOUT = 4009
    SESSION_REPLACED = 4010
    RECONNECT_BACKOFF = 4013
    TOO_MANY_SESSIONS = 4014


class Permissions:
    VIEW_CHANNEL = 1 << 0
    SEND_MESSAGES = 1 << 1
    MANAGE_MESSAGES = 1 << 2
    CONNECT = 1 << 3
    SPEAK = 1 << 4
    MANAGE_CHANNELS = 1 << 7
    MANAGE_GUILD = 1 << 8
    KICK_MEMBERS = 1 << 9
    BAN_MEMBERS = 1 << 10
    ADMINISTRATOR = 1 << 11
    ATTACH_FILES = 1 << 12
    ADD_REACTIONS = 1 << 13
    MENTION_EVERYONE = 1 << 15
    MANAGE_WEBHOOKS = 1 << 20


RCORD_EPOCH_MS = 1_767_225_600_000
API_PREFIX = "/api/v1"


def snowflake_time(snowflake: str | int) -> int:
    return (int(snowflake) >> 22) + RCORD_EPOCH_MS


def normalize_base_url(raw: str) -> str:
    trimmed = raw.strip().rstrip("/")
    parts = urlsplit(trimmed)
    if parts.scheme not in ("http", "https") or not parts.netloc:
        raise ValueError(f"base_url must start with http:// or https://, got {raw}")
    if trimmed.endswith(API_PREFIX):
        trimmed = trimmed[: -len(API_PREFIX)]
    return trimmed


def is_cleartext_remote(url: str) -> bool:
    parts = urlsplit(url)
    return parts.scheme in ("http", "ws") and parts.hostname not in ("localhost", "127.0.0.1", "::1")


def gateway_url_of(base_url: str) -> str:
    parts = urlsplit(normalize_base_url(base_url))
    scheme = "wss" if parts.scheme == "https" else "ws"
    path = parts.path.rstrip("/") + "/gateway"
    return urlunsplit((scheme, parts.netloc, path, "", ""))
